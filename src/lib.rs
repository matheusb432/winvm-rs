//! winvm-rs — spin up a lean Windows 11 test VM from Linux. CLI built on clap-derive (ADR-0002):
//! the `Cli`/`Command` structs are the single source of truth for `--help`/`--version`/validation.
//! The command surface depends only on the [`provider::Provider`] seam (ADR-0001), so the VM
//! backend can change without touching commands. Data goes to stdout; diagnostics and the exit
//! code are the machine signal.

use std::{
    path::PathBuf,
    process::{Command as ProcessCommand, Stdio},
};

use anyhow::Context;
use clap::{Parser, Subcommand};

use crate::provider::{Provider, SendRequest, VmConfig, VmStatus, dockur::Dockur};

pub mod provider;

/// winvm-rs — spin up a lean Windows 11 test VM from Linux.
#[derive(Parser)]
#[command(name = "winvm-rs", version, about, long_about = None, arg_required_else_help = true, styles = clap_cargo::style::CLAP_STYLING)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// VM lifecycle commands. Each maps 1:1 to a [`provider::Provider`] method.
#[derive(Subcommand)]
pub enum Command {
    /// Provision a new lean Windows 11 VM (first-time install — slow).
    Create,
    /// Start the Windows VM.
    Up,
    /// Stop the Windows VM.
    Down,
    /// Show the VM's current state.
    Status,
    /// Copy a release build into the VM and run it.
    Test {
        /// Path to the build artifact (e.g. the `.exe`) to run inside the VM.
        artifact: PathBuf,
    },
    /// Copy files or directories into the VM shared folder without starting it.
    Send {
        /// Replace existing destinations in the shared folder.
        #[arg(long)]
        force: bool,
        /// Files or directories to copy into the shared folder; defaults to the contents of
        /// shared-vm/.
        paths: Vec<PathBuf>,
    },
    /// Bring the VM up (create or start as needed) and open its viewer to use it.
    Open,
}

/// Launches a URL in the host's default browser. A seam (like the docker runner) so the bring-up
/// orchestration is unit-testable without spawning a real browser.
trait Browser {
    /// Opens `url` in the host browser.
    ///
    /// # Errors
    ///
    /// Propagates a failure to spawn the platform launcher or a non-zero exit from it.
    fn open(&self, url: &str) -> anyhow::Result<()>;
}

struct SystemBrowser;

impl Browser for SystemBrowser {
    fn open(&self, url: &str) -> anyhow::Result<()> {
        let mut command = browser_command(url);
        run_browser_command(&mut command, url)
    }
}

fn run_browser_command(command: &mut ProcessCommand, url: &str) -> anyhow::Result<()> {
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .with_context(|| format!("failed to launch a browser for {url}"))?;
    if status.success() {
        Ok(())
    } else {
        anyhow::bail!("browser launcher exited with status {status}")
    }
}

#[cfg(target_os = "windows")]
fn browser_command(url: &str) -> ProcessCommand {
    let mut cmd = ProcessCommand::new("cmd");
    cmd.args(["/C", "start", "", url]);
    cmd
}

#[cfg(target_os = "macos")]
fn browser_command(url: &str) -> ProcessCommand {
    let mut cmd = ProcessCommand::new("open");
    cmd.arg(url);
    cmd
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn browser_command(url: &str) -> ProcessCommand {
    let mut cmd = ProcessCommand::new("xdg-open");
    cmd.arg(url);
    cmd
}

/// Idempotent end-user bring-up: provision a fresh VM, start a stopped one, leave a live one
/// alone, then open the viewer so the VM is usable like an end-user would.
fn open_vm(provider: &impl Provider, browser: &impl Browser) -> anyhow::Result<()> {
    match provider.status()? {
        VmStatus::NotCreated => provider.create()?,
        VmStatus::Stopped => provider.up()?,
        VmStatus::Provisioning | VmStatus::Running | VmStatus::Unknown => {}
    }
    if let Some(url) = provider.viewer_url() {
        eprintln!("opening the Windows VM viewer at {url}");
        browser.open(&url)?;
    }
    Ok(())
}

/// Dispatches the parsed CLI to the selected provider and returns the process exit code.
///
/// # Errors
///
/// Propagates any [`provider::ProviderError`] the backend bubbles up; `main` maps it to exit
/// code 1.
pub fn run(cli: Cli) -> anyhow::Result<i32> {
    // ? one backend today -> construct it concretely (ADR-0001); runtime selection would move
    // ? this to a `Box<dyn Provider>` or a provider enum.
    let provider = Dockur::new(VmConfig::resolve()?);
    run_with_provider(cli, &provider)
}

fn run_with_provider(cli: Cli, provider: &impl Provider) -> anyhow::Result<i32> {
    match cli.command {
        Command::Create => provider.create()?,
        Command::Up => provider.up()?,
        Command::Down => provider.down()?,
        Command::Status => println!("{}", provider.status()?),
        Command::Test { artifact } => provider.test(&artifact)?,
        Command::Send { force, paths } => {
            let report = provider.send(SendRequest { force, paths })?;
            for entry in report.entries {
                println!("sent {} -> {}", entry.name, entry.guest_dest);
            }
            println!("guest root: {}", report.guest_root);
        }
        Command::Open => open_vm(provider, &SystemBrowser)?,
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        path::Path,
    };

    use super::*;
    use crate::provider::{ProviderError, VmStatus};

    #[derive(Default)]
    struct RecordingProvider {
        calls: RefCell<Vec<&'static str>>,
        sent: RefCell<Vec<(bool, Vec<PathBuf>)>>,
        // None -> Stopped; set to script what `status` reports.
        next_status: Cell<Option<VmStatus>>,
    }

    impl Provider for RecordingProvider {
        fn create(&self) -> Result<(), ProviderError> {
            self.calls.borrow_mut().push("create");
            Ok(())
        }

        fn up(&self) -> Result<(), ProviderError> {
            self.calls.borrow_mut().push("up");
            Ok(())
        }

        fn down(&self) -> Result<(), ProviderError> {
            self.calls.borrow_mut().push("down");
            Ok(())
        }

        fn status(&self) -> Result<VmStatus, ProviderError> {
            self.calls.borrow_mut().push("status");
            Ok(self.next_status.get().unwrap_or(VmStatus::Stopped))
        }

        fn test(&self, _artifact: &Path) -> Result<(), ProviderError> {
            self.calls.borrow_mut().push("test");
            Ok(())
        }

        fn send(
            &self,
            request: crate::provider::SendRequest,
        ) -> Result<crate::provider::SendReport, ProviderError> {
            self.calls.borrow_mut().push("send");
            self.sent
                .borrow_mut()
                .push((request.force, request.paths.clone()));
            Ok(crate::provider::SendReport {
                entries: Vec::new(),
                guest_root: crate::provider::GuestRoot::try_new("\\\\host.lan\\Data".to_owned())
                    .unwrap(),
            })
        }

        fn viewer_url(&self) -> Option<String> {
            Some("http://viewer".to_owned())
        }
    }

    #[derive(Default)]
    struct RecordingBrowser {
        opened: RefCell<Vec<String>>,
    }

    impl Browser for RecordingBrowser {
        fn open(&self, url: &str) -> anyhow::Result<()> {
            self.opened.borrow_mut().push(url.to_owned());
            Ok(())
        }
    }

    #[test]
    fn lifecycle_commands_parse() {
        for cmd in ["create", "up", "down", "status"] {
            assert!(
                Cli::try_parse_from(["winvm-rs", cmd]).is_ok(),
                "`{cmd}` should parse"
            );
        }
    }

    #[test]
    fn test_command_takes_an_artifact_path() {
        let cli = Cli::try_parse_from(["winvm-rs", "test", "build/app.exe"]).unwrap();
        let Command::Test { artifact } = cli.command else {
            panic!("expected the `test` command");
        };
        assert_eq!(artifact, PathBuf::from("build/app.exe"));
    }

    #[test]
    fn send_command_takes_one_or_more_paths_and_optional_force() {
        let cli =
            Cli::try_parse_from(["winvm-rs", "send", "--force", "dist/app.exe", "dist/assets"])
                .unwrap();
        let Command::Send { force, paths } = cli.command else {
            panic!("expected the `send` command");
        };
        assert!(force);
        assert_eq!(
            paths,
            [PathBuf::from("dist/app.exe"), PathBuf::from("dist/assets")]
        );
    }

    #[test]
    fn send_can_omit_paths_to_use_the_default_shared_vm_folder() {
        let cli = Cli::try_parse_from(["winvm-rs", "send"]).unwrap();
        let Command::Send { force, paths } = cli.command else {
            panic!("expected the `send` command");
        };
        assert!(!force);
        assert!(paths.is_empty());
    }

    #[test]
    fn test_requires_an_artifact() {
        assert!(Cli::try_parse_from(["winvm-rs", "test"]).is_err());
    }

    #[test]
    fn unknown_command_is_rejected() {
        assert!(Cli::try_parse_from(["winvm-rs", "bogus"]).is_err());
    }

    #[test]
    fn no_args_is_rejected() {
        // arg_required_else_help -> clap shows help and errors instead of dispatching.
        assert!(Cli::try_parse_from(["winvm-rs"]).is_err());
    }

    #[test]
    fn create_dispatches_to_the_provider_without_touching_the_backend() {
        let cli = Cli::try_parse_from(["winvm-rs", "create"]).unwrap();
        let provider = RecordingProvider::default();

        assert_eq!(run_with_provider(cli, &provider).unwrap(), 0);
        assert_eq!(*provider.calls.borrow(), ["create"]);
    }

    #[test]
    fn send_dispatches_to_the_provider_without_lifecycle_work() {
        let cli =
            Cli::try_parse_from(["winvm-rs", "send", "--force", "dist/app.exe", "dist/assets"])
                .unwrap();
        let provider = RecordingProvider::default();

        assert_eq!(run_with_provider(cli, &provider).unwrap(), 0);

        assert_eq!(*provider.calls.borrow(), ["send"]);
        assert_eq!(
            *provider.sent.borrow(),
            [(
                true,
                vec![PathBuf::from("dist/app.exe"), PathBuf::from("dist/assets")]
            )]
        );
    }

    #[test]
    fn open_command_parses() {
        assert!(Cli::try_parse_from(["winvm-rs", "open"]).is_ok());
    }

    #[test]
    fn open_creates_then_opens_the_viewer_when_no_vm_exists() {
        let provider = RecordingProvider::default();
        provider.next_status.set(Some(VmStatus::NotCreated));
        let browser = RecordingBrowser::default();

        open_vm(&provider, &browser).unwrap();

        assert_eq!(*provider.calls.borrow(), ["status", "create"]);
        assert_eq!(*browser.opened.borrow(), ["http://viewer"]);
    }

    #[test]
    fn open_starts_a_stopped_vm_then_opens_the_viewer() {
        let provider = RecordingProvider::default();
        provider.next_status.set(Some(VmStatus::Stopped));
        let browser = RecordingBrowser::default();

        open_vm(&provider, &browser).unwrap();

        assert_eq!(*provider.calls.borrow(), ["status", "up"]);
        assert_eq!(*browser.opened.borrow(), ["http://viewer"]);
    }

    #[test]
    fn open_only_opens_the_viewer_when_the_vm_is_already_running() {
        let provider = RecordingProvider::default();
        provider.next_status.set(Some(VmStatus::Running));
        let browser = RecordingBrowser::default();

        open_vm(&provider, &browser).unwrap();

        assert_eq!(*provider.calls.borrow(), ["status"]);
        assert_eq!(*browser.opened.borrow(), ["http://viewer"]);
    }

    #[cfg(unix)]
    #[test]
    fn browser_launcher_accepts_noisy_successful_openers() {
        let mut cmd = ProcessCommand::new("sh");
        cmd.args(["-c", "printf 'Gtk warning from browser\\n' >&2"]);

        run_browser_command(&mut cmd, "http://viewer").unwrap();
    }
}
