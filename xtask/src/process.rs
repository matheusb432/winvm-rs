use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::task::Step;

pub(super) fn run_step(step: &Step) -> Result<()> {
    let status = command(step)
        .status()
        .with_context(|| format!("failed to run {}", step.label()))?;
    if status.success() {
        Ok(())
    } else {
        bail!("{} failed with status {status}", step.label())
    }
}

pub(super) fn step_succeeds(step: &Step) -> Result<bool> {
    command(step)
        .status()
        .with_context(|| format!("failed to run {}", step.label()))
        .map(|status| status.success())
}

fn command(step: &Step) -> Command {
    let mut command = Command::new(step.program());
    command.args(step.arguments());
    command
}
