use std::{
    env,
    path::{Path, PathBuf},
};

use anyhow::Result;

use crate::{process, task::Step};

pub(super) fn build() -> Result<()> {
    process::run_step(&Step::new(
        "cargo build --release",
        "cargo",
        ["build", "--release"],
    ))
}

pub(super) fn binary_path() -> PathBuf {
    if let Some(path) = env::var_os("WINVM_RS_RELEASE_BIN") {
        PathBuf::from(path)
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join("release")
            .join(binary_name())
    }
}

pub(super) fn binary_name() -> &'static str {
    if cfg!(windows) {
        "winvm-rs.exe"
    } else {
        "winvm-rs"
    }
}
