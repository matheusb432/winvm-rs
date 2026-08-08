//! Embedded dev/release automation for this repository.

use anyhow::Result;
use clap::Parser;

mod architecture;
mod cli;
mod fmt;
mod install;
mod proc;
mod run;
mod testing;

fn main() {
    match dispatch(&cli::Cli::parse()) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("Error: {e:#}");
            std::process::exit(1);
        }
    }
}

fn dispatch(cli: &cli::Cli) -> Result<i32> {
    match &cli.command {
        cli::Command::Build => {
            run::build_release()?;
            Ok(0)
        }
        cli::Command::Check => {
            fmt::run(true)?;
            architecture::run()?;
            Ok(0)
        }
        cli::Command::Fmt { check } => {
            fmt::run(*check)?;
            Ok(0)
        }
        cli::Command::Test(arguments) => {
            testing::run(arguments)?;
            Ok(0)
        }
        cli::Command::Run { args } => run::run_release(args),
        cli::Command::Install | cli::Command::Update => {
            install::install()?;
            Ok(0)
        }
        cli::Command::Uninstall {
            remove_config,
            force,
        } => {
            install::uninstall(*remove_config, *force)?;
            Ok(0)
        }
    }
}
