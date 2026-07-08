use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result};

use crate::proc;

pub(super) fn build_release() -> Result<()> {
    let mut command = Command::new("cargo");
    command.args(["build", "--release"]);
    proc::run("cargo build --release", &mut command)
}

pub(super) fn run_release(args: &[String]) -> Result<i32> {
    let binary = release_bin_path()?;
    if !binary.is_file() {
        build_release()?;
    }

    let status = Command::new(&binary)
        .args(args)
        .status()
        .with_context(|| format!("failed to run {}", binary.display()))?;

    Ok(status.code().unwrap_or(1))
}

pub(super) fn release_bin_path() -> Result<PathBuf> {
    if let Some(path) = env::var_os("WINVM_RS_RELEASE_BIN") {
        Ok(PathBuf::from(path))
    } else {
        Ok(repo_root()?
            .join("target")
            .join("release")
            .join(cli_bin_name()))
    }
}

pub(super) fn repo_root() -> Result<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .context("xtask manifest directory has no parent")
}

pub(super) fn cli_bin_name() -> String {
    if cfg!(windows) {
        "winvm-rs.exe".to_owned()
    } else {
        "winvm-rs".to_owned()
    }
}

pub(super) fn ensure_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    Ok(())
}
