mod browser;
mod cli;

use std::{path::PathBuf, process::ExitCode};

use anyhow::{Context, Result};
use browser::SystemViewer;
use clap::Parser;
use cli::{Cli, Command};
use winvm_application::vm::{
    VmStatus,
    create_vm::{self, CreateVm},
    get_vm_status::{self, GetVmStatus},
    open_vm::{self, OpenVm},
    send_files::{self, ExistingDestinationPolicy, SendFiles},
    start_vm::{self, StartVm},
    stop_vm::{self, StopVm},
    test_release::{self, TestRelease},
};
use winvm_infra::dockur::{Dockur, DockurConfig};

const SHARED_VM_PATH: &str = env!(
    "SHARED_VM_PATH",
    "SHARED_VM_PATH must be set at compile time to an absolute shared-vm directory; build from the repository root or export SHARED_VM_PATH before running Cargo"
);

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Create => create_vm::execute(CreateVm, &configured_vm()?)?,
        Command::Up => start_vm::execute(StartVm, &configured_vm()?)?,
        Command::Down => stop_vm::execute(StopVm, &configured_vm()?)?,
        Command::Status => println!(
            "{}",
            status_label(get_vm_status::execute(GetVmStatus, &configured_vm()?)?)
        ),
        Command::Test { artifact } => {
            let request = TestRelease::try_new(artifact)?;
            test_release::execute(request, &configured_vm()?)?;
        }
        Command::Send { force, paths } => {
            let destination_policy = if force {
                ExistingDestinationPolicy::Replace
            } else {
                ExistingDestinationPolicy::RefreshFiles
            };
            let request = if paths.is_empty() {
                SendFiles::try_from_default_directory(
                    PathBuf::from(SHARED_VM_PATH),
                    destination_policy,
                )
                .context("invalid compiled SHARED_VM_PATH")?
            } else {
                SendFiles::try_from_paths(paths, destination_policy)?
            };
            let result = send_files::execute(request, &configured_vm()?)?;
            for entry in result.entries() {
                println!("sent {} -> {}", entry.name(), entry.guest_destination());
            }
            println!("guest root: {}", send_files::SendFilesOk::guest_root());
        }
        Command::Open => open_vm::execute(OpenVm, &configured_vm()?, &SystemViewer)?,
    }
    Ok(())
}

fn configured_vm() -> Result<Dockur> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .context("CLI package is outside its workspace")?;
    Ok(Dockur::new(DockurConfig::resolve_in(root.to_path_buf())?))
}

const fn status_label(status: VmStatus) -> &'static str {
    match status {
        VmStatus::NotCreated => "not created",
        VmStatus::Provisioning => "provisioning",
        VmStatus::Stopped => "stopped",
        VmStatus::Running => "running",
        VmStatus::Unknown => "unknown",
    }
}
