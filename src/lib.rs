//! winvm-rs — spin up a lean Windows 11 test VM from Linux. CLI built on clap-derive (ADR-0002):
//! the `Cli`/`Command` structs are the single source of truth for `--help`/`--version`/validation.
//! The command surface depends only on the [`provider::Provider`] seam (ADR-0001), so the VM
//! backend can change without touching commands. Data goes to stdout; diagnostics and the exit
//! code are the machine signal.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::provider::{Provider, VmConfig, dockur::Dockur};

pub mod provider;

/// winvm-rs — spin up a lean Windows 11 test VM from Linux.
#[derive(Parser)]
#[command(name = "winvm-rs", version, about, long_about = None, arg_required_else_help = true)]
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
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{ProviderError, VmStatus};
    use std::{cell::RefCell, path::Path};

    #[derive(Default)]
    struct RecordingProvider {
        calls: RefCell<Vec<&'static str>>,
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
            Ok(VmStatus::Stopped)
        }

        fn test(&self, _artifact: &Path) -> Result<(), ProviderError> {
            self.calls.borrow_mut().push("test");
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
}
