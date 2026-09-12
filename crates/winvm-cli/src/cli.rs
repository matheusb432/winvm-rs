use std::{num::NonZeroU64, path::PathBuf};

use clap::{Args, Parser, Subcommand};
use winvm_application::vm::{JobId, StateName};

#[derive(Parser)]
#[command(name = "winvm-rs", version, about = "A persistent Windows VM toolbox for local Linux hosts", arg_required_else_help = true, styles = clap_cargo::style::CLAP_STYLING)]
pub(super) struct Cli {
    /// Data directory (default: `WINVM_RS_HOME`, then XDG_DATA_HOME/winvm-rs).
    #[arg(long, global = true)]
    pub(super) home: Option<PathBuf>,
    /// Emit JSON on stdout; errors remain on stderr. Guest failures return 1.
    #[arg(long, global = true)]
    pub(super) json: bool,
    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Start the selected state and wait for guest command execution.
    Up,
    /// Shut Windows down gracefully; preserve its disk and job logs.
    Down,
    /// Show the selected state, container power, and guest readiness.
    Status,
    /// Start the selected state and open the desktop viewer (also during setup).
    Open,
    /// Manage complete, persistent Windows disk states.
    State {
        #[command(subcommand)]
        command: StateCommand,
    },
    /// Run an executable with literal arguments as the standard Windows user.
    Exec(Execute),
    /// Launch an app in the visible desktop and return its job ID.
    Launch(Execute),
    /// Run a UTF-8 .cmd or .bat file in Windows.
    Script {
        #[command(flatten)]
        options: JobOptions,
        path: PathBuf,
        #[arg(last = true)]
        arguments: Vec<String>,
    },
    /// Copy a host file or directory to an exact guest path.
    Send {
        #[command(flatten)]
        options: JobOptions,
        source: PathBuf,
        destination: String,
        #[arg(long)]
        force: bool,
    },
    /// Copy a guest file or directory to an exact host path.
    Get {
        #[command(flatten)]
        options: JobOptions,
        source: String,
        destination: PathBuf,
        #[arg(long)]
        force: bool,
    },
    /// Save the visible Windows desktop as a PNG file.
    Screenshot { destination: PathBuf },
    /// Inspect, wait for, or cancel commands in the selected state.
    Jobs {
        #[command(subcommand)]
        command: JobsCommand,
    },
    /// Stage guest control setup for an imported VM; print the installer path.
    GuestSetup,
}

#[derive(Args, Clone, Copy)]
pub(super) struct JobOptions {
    /// Run explicitly as SYSTEM; required for service management and privileged installers.
    #[arg(long)]
    pub(super) elevated: bool,
    /// Kill the process tree after this many seconds (maximum: 604800).
    #[arg(long, default_value = "300", value_parser = duration_seconds)]
    pub(super) timeout: NonZeroU64,
}

#[derive(Args)]
pub(super) struct Execute {
    #[command(flatten)]
    pub(super) options: JobOptions,
    /// Return a job ID immediately; leave the process running in Windows.
    #[arg(long)]
    pub(super) detach: bool,
    /// Working directory inside Windows; defaults to the account's profile.
    #[arg(long)]
    pub(super) cwd: Option<String>,
    /// Set a guest environment variable (repeatable).
    #[arg(long = "env", value_parser = environment)]
    pub(super) environment: Vec<(String, String)>,
    /// Executable and literal arguments. Use cmd.exe /c explicitly for shell syntax.
    #[arg(last = true, required = true, num_args = 1..)]
    pub(super) command: Vec<String>,
}

fn environment(value: &str) -> Result<(String, String), String> {
    let (key, value) = value
        .split_once('=')
        .ok_or("environment must be KEY=VALUE")?;
    if key.is_empty() {
        return Err("environment key cannot be empty".into());
    }
    Ok((key.into(), value.into()))
}

#[derive(Subcommand)]
pub(super) enum StateCommand {
    List,
    /// Create a fresh state. The first state becomes selected automatically.
    Create {
        name: StateName,
    },
    /// Copy an existing state, including installed tools. Requires a stopped VM.
    Clone {
        source: StateName,
        name: StateName,
    },
    /// Copy a legacy Dockur storage directory; the original remains untouched.
    Import {
        name: StateName,
        storage: PathBuf,
    },
    /// Select a state while the VM is stopped.
    Use {
        name: StateName,
    },
    /// Replace a state with fresh Windows or a copy of another state.
    Reset {
        name: StateName,
        #[arg(long, required_unless_present = "from", conflicts_with = "from")]
        fresh: bool,
        #[arg(long)]
        from: Option<StateName>,
    },
    /// Delete an unselected state while the VM is stopped.
    Remove {
        name: StateName,
    },
}

#[derive(Subcommand)]
pub(super) enum JobsCommand {
    List,
    Show {
        id: JobId,
    },
    Logs {
        id: JobId,
        /// Maximum bytes from the end of each output stream.
        #[arg(long, default_value = "1048576")]
        tail: NonZeroU64,
    },
    Wait {
        id: JobId,
        /// Bound this host-side wait; does not cancel the guest job.
        #[arg(long, default_value = "300", value_parser = duration_seconds)]
        timeout: NonZeroU64,
    },
    /// Terminate the command and all descendants it owns.
    Cancel {
        id: JobId,
    },
}

fn duration_seconds(value: &str) -> Result<NonZeroU64, String> {
    let seconds = value
        .parse::<NonZeroU64>()
        .map_err(|error| error.to_string())?;
    if seconds.get() > 604_800 {
        return Err("timeout cannot exceed 604800 seconds".into());
    }
    Ok(seconds)
}
