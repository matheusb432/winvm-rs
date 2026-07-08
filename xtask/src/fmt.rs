use std::{fs, process::Command};

use anyhow::{Context, Result};

use crate::proc;

pub(super) fn run(check: bool) -> Result<()> {
    run_taplo(check)?;
    run_rustfmt(check)?;
    if check {
        run_clippy()?;
    }
    Ok(())
}

fn run_taplo(check: bool) -> Result<()> {
    let mut command = Command::new("taplo");
    command.arg("fmt");
    if check {
        command.arg("--check");
    }
    proc::run("taplo fmt", &mut command)
}

fn run_rustfmt(check: bool) -> Result<()> {
    let toolchain = fs::read_to_string(".rustfmt-nightly")
        .context("failed to read .rustfmt-nightly")?
        .trim()
        .to_owned();
    let mut command = Command::new("cargo");
    command.arg(format!("+{toolchain}")).arg("fmt");
    if check {
        command.arg("--check");
    }
    proc::run("cargo fmt", &mut command)
}

fn run_clippy() -> Result<()> {
    let mut command = Command::new("cargo");
    command.args([
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]);
    proc::run("cargo clippy", &mut command)
}
