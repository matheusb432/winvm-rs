//! winvm-rs - CLI built on clap-derive (ADR-0002): the `Cli`/`Command` structs are the
//! single source of truth for `--help`/`--version`/validation. Replace the placeholder
//! `Command` variants with the real surface. Data goes to stdout; diagnostics and the exit
//! code are the machine signal.

use clap::{Parser, Subcommand};

/// winvm-rs — spin up a lean Windows 11 test VM from Linux.
#[derive(Parser)]
#[command(name = "winvm-rs", version, about, long_about = None, arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// Subcommands. Placeholder surface — swap in real commands as the tool grows.
#[derive(Subcommand)]
pub enum Command {
    /// Greet someone (placeholder; remove once real commands land).
    Hello {
        /// Who to greet.
        #[arg(default_value = "world")]
        name: String,
    },
}

/// Dispatches the parsed CLI and returns the process exit code.
///
/// # Errors
///
/// Propagates any error a subcommand bubbles up; `main` maps it to exit code 1.
pub fn run(cli: Cli) -> anyhow::Result<i32> {
    match cli.command {
        Command::Hello { name } => {
            println!("hello, {name}");
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn hello_defaults_to_world_and_exits_ok() {
        let cli = Cli::try_parse_from(["winvm-rs", "hello"]).unwrap();
        assert_eq!(run(cli).unwrap(), 0);
    }

    #[test]
    fn unknown_command_is_rejected_by_clap() {
        assert!(Cli::try_parse_from(["winvm-rs", "bogus"]).is_err());
    }

    #[test]
    fn no_args_is_rejected_by_clap() {
        // arg_required_else_help -> clap shows help and errors instead of dispatching.
        assert!(Cli::try_parse_from(["winvm-rs"]).is_err());
    }
}
