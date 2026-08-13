use std::path::PathBuf;

use anyhow::{Context, Result};

pub(super) fn repository_root() -> Result<PathBuf> {
    let manifest_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_directory
        .parent()
        .map(std::path::Path::to_path_buf)
        .context("xtask manifest directory has no parent")
}
