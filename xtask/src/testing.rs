use std::process::Command;

use anyhow::Result;

use crate::proc;

pub(super) fn run(verbose: bool, cargo_args: &[String]) -> Result<()> {
    let mut cargo = Command::new("cargo");
    cargo.arg("test");
    if !verbose && cargo_args.is_empty() {
        cargo.arg("--quiet");
    }
    cargo.args(cargo_args);
    proc::run("cargo test", &mut cargo)?;

    let mut shellspec = Command::new("shellspec");
    proc::run("shellspec", &mut shellspec)
}
