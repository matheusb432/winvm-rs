use std::process::Command;

use anyhow::{Context, Result, bail};

pub(super) fn run(label: &str, command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("failed to run {label}"))?;
    if status.success() {
        Ok(())
    } else {
        bail!("{label} failed with status {status}");
    }
}
