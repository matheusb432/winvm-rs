use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask", about = "winvm-rs repository automation", styles = clap_cargo::style::CLAP_STYLING)]
pub(super) struct Cli {
    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Build the release binary at target/release/winvm-rs[.exe].
    Build,
    /// Format Rust and TOML; --check also runs clippy -D warnings.
    Fmt {
        /// Check formatting and clippy without writing changes.
        #[arg(long)]
        check: bool,
    },
    /// Run cargo tests and the remaining `ShellSpec` setup suite.
    Test {
        /// Stream full cargo test output instead of the quiet default.
        #[arg(long)]
        verbose: bool,
        /// Extra arguments forwarded to cargo test after the default flags.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        cargo_args: Vec<String>,
    },
    /// Build the release binary if missing, then run it with forwarded arguments.
    Run {
        /// Arguments forwarded to winvm-rs. Use `--` before winvm-rs flags.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Build and install the binary into `WINVM_RS_BINDIR` or ~/.local/bin.
    Install,
    /// Remove the installed binary.
    Uninstall {
        /// Also remove winvm-rs.toml and winvm-rs.secrets.toml from the current directory.
        #[arg(long)]
        remove_config: bool,
        /// Do not prompt before deleting config files.
        #[arg(long, requires = "remove_config")]
        force: bool,
    },
    /// Rebuild and refresh the installed binary in place.
    Update,
}
