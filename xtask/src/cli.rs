use clap::{Args, Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask", about = "winvm-rs repository automation", styles = clap_cargo::style::CLAP_STYLING)]
pub(super) struct Cli {
    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Run the complete read-only static quality gate.
    Check,
    /// Reject forbidden outward workspace dependency edges.
    CheckArchitecture,
    /// Run Cargo and `ShellSpec` tests through the shared test runner.
    Test(TestArguments),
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
}

#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(super) struct TestArguments {
    #[command(subcommand)]
    pub(super) command: Option<TestCommand>,
    /// Stream full selected-test output instead of the quiet default.
    #[arg(long)]
    pub(super) verbose: bool,
    /// Emit one JSON test report to stdout.
    #[arg(long)]
    pub(super) json: bool,
    /// Arguments forwarded unchanged to `cargo test`; supplying any selects only Cargo.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub(super) cargo_args: Vec<String>,
}

#[derive(Subcommand)]
pub(super) enum TestCommand {
    /// Collect workspace test coverage with cargo-llvm-cov.
    Coverage(TestCoverageArguments),
}

#[derive(Args)]
#[command(disable_help_flag = true)]
pub(super) struct TestCoverageArguments {
    /// Extra cargo-llvm-cov arguments; output defaults to --quiet when unspecified.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub(super) arguments_extra: Vec<String>,
}
