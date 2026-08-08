//! Embedded dev/release automation for this repository.

use anyhow::Result;
use clap::Parser;

mod architecture;
mod check;
mod cli;
mod install;
mod process;
mod project;
mod release;
mod task;
mod testing;

fn main() {
    if let Err(error) = dispatch(&cli::Cli::parse()) {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}

fn dispatch(cli: &cli::Cli) -> Result<()> {
    match &cli.command {
        cli::Command::Check => check::run(),
        cli::Command::CheckArchitecture => architecture::run(),
        cli::Command::Test(arguments) => testing::run(arguments),
        cli::Command::Install => install::install(),
        cli::Command::Uninstall {
            remove_config,
            force,
        } => install::uninstall(*remove_config, *force),
    }
}
