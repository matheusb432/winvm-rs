use std::{env, fs, path::PathBuf};

use anyhow::{Context, Result};

use crate::{process, project, task::Step};

pub(super) fn build() -> Result<()> {
    process::run_step(&Step::new(
        "cargo build --release",
        "cargo",
        ["build", "--release"],
    ))
}

pub(super) fn binary_path() -> Result<PathBuf> {
    if let Some(path) = env::var_os("WINVM_RS_RELEASE_BIN") {
        Ok(PathBuf::from(path))
    } else {
        Ok(project::repository_root()?
            .join("target")
            .join("release")
            .join(binary_name()))
    }
}

pub(super) fn binary_name() -> &'static str {
    if cfg!(windows) {
        "winvm-rs.exe"
    } else {
        "winvm-rs"
    }
}

pub(super) fn ensure_parent_directory(path: &std::path::Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    Ok(())
}
