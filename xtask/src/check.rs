use std::ffi::OsString;

use anyhow::{Context, Result};

use crate::{
    project,
    task::{self, Step},
};

pub(super) fn run() -> Result<()> {
    let rustfmt_toolchain = project::rustfmt_toolchain()?;
    let executable = std::env::current_exe().context("failed to resolve the xtask executable")?;
    task::check_all(steps(&rustfmt_toolchain, executable.into_os_string()))
}

fn steps(rustfmt_toolchain: &str, xtask_executable: OsString) -> Vec<Step> {
    vec![
        Step::new("taplo", "taplo", ["fmt", "--check"]),
        Step::new(
            "rustfmt",
            "cargo",
            [
                format!("+{rustfmt_toolchain}"),
                "fmt".to_owned(),
                "--check".to_owned(),
            ],
        ),
        Step::new("markdown", "rumdl", ["fmt", "--check", "."]),
        Step::new(
            "clippy",
            "cargo",
            [
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        Step::new("ast-grep", "ast-grep", ["scan"]),
        Step::new("architecture", xtask_executable, ["check-architecture"]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_check_keeps_every_quality_gate_in_order() {
        assert_eq!(
            steps("nightly-2026-07-01", OsString::from("xtask")),
            vec![
                Step::new("taplo", "taplo", ["fmt", "--check"]),
                Step::new(
                    "rustfmt",
                    "cargo",
                    ["+nightly-2026-07-01", "fmt", "--check"],
                ),
                Step::new("markdown", "rumdl", ["fmt", "--check", "."]),
                Step::new(
                    "clippy",
                    "cargo",
                    [
                        "clippy",
                        "--workspace",
                        "--all-targets",
                        "--",
                        "-D",
                        "warnings",
                    ],
                ),
                Step::new("ast-grep", "ast-grep", ["scan"]),
                Step::new("architecture", "xtask", ["check-architecture"]),
            ]
        );
    }
}
