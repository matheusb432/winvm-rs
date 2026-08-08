use std::{fs, path::PathBuf};

use anyhow::{Context, Result, bail};

pub(super) fn repository_root() -> Result<PathBuf> {
    let manifest_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_directory
        .parent()
        .map(std::path::Path::to_path_buf)
        .context("xtask manifest directory has no parent")
}

pub(super) fn rustfmt_toolchain() -> Result<String> {
    let path = repository_root()?.join(".rustfmt-nightly");
    let toolchain =
        fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    let toolchain = toolchain.trim();
    if toolchain.is_empty() {
        bail!("{} must name a Rust toolchain", path.display());
    }
    Ok(toolchain.to_owned())
}
