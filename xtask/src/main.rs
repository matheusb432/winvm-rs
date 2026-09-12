use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod architecture;

#[derive(Parser)]
#[command(name = "xtask", about = "winvm-rs repository checks", styles = clap_cargo::style::CLAP_STYLING)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Reject forbidden outward workspace dependency edges.
    CheckArchitecture,
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::CheckArchitecture => architecture::run(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
