use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "winvm-rs", version, about, long_about = None, arg_required_else_help = true, styles = clap_cargo::style::CLAP_STYLING)]
pub(super) struct Cli {
    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Provision a new lean Windows 11 VM. The first installation is slow.
    Create,
    /// Start the Windows VM.
    Up,
    /// Stop the Windows VM.
    Down,
    /// Show the VM's current state.
    Status,
    /// Copy a release build into the VM and run it.
    Test {
        /// Build artifact to run inside the VM.
        artifact: PathBuf,
    },
    /// Copy files or directories into the VM shared folder without starting it.
    Send {
        /// Replace existing destinations in the shared folder.
        #[arg(long)]
        force: bool,
        /// Sources to copy. With no sources, use the compile-time `SHARED_VM_PATH` directory.
        paths: Vec<PathBuf>,
    },
    /// Create or start the VM and open its viewer.
    Open,
}
