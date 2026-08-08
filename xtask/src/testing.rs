use std::process::Command;

use anyhow::Result;

use crate::{
    cli::{TestArguments, TestCommand},
    proc,
};

pub(super) fn run(arguments: &TestArguments) -> Result<()> {
    if let Some(TestCommand::Coverage(coverage)) = &arguments.command {
        return run_coverage(&coverage.arguments_extra);
    }

    let mut cargo = Command::new("cargo");
    cargo.args(cargo_test_arguments(
        arguments.verbose,
        &arguments.cargo_args,
    ));
    proc::run("cargo test", &mut cargo)?;

    let mut shellspec = Command::new("shellspec");
    proc::run("shellspec", &mut shellspec)
}

fn cargo_test_arguments(verbose: bool, arguments_extra: &[String]) -> Vec<String> {
    let mut arguments = vec!["test".to_string(), "--workspace".to_string()];
    if !verbose && arguments_extra.is_empty() {
        arguments.push("--quiet".to_string());
    }
    arguments.extend(arguments_extra.iter().cloned());
    arguments
}

fn run_coverage(arguments_extra: &[String]) -> Result<()> {
    let mut cargo = Command::new("cargo");
    cargo.args(coverage_arguments(arguments_extra));
    proc::run("test coverage", &mut cargo)?;
    if coverage_cleanup_is_required(arguments_extra) {
        let mut cargo = Command::new("cargo");
        cargo.args(["clean", "--target-dir", "target/llvm-cov-target"]);
        proc::run("clean coverage artifacts", &mut cargo)?;
    }
    Ok(())
}

fn coverage_arguments(arguments_extra: &[String]) -> Vec<String> {
    let mut arguments = vec!["llvm-cov".to_string(), "--workspace".to_string()];
    if !coverage_output_is_explicit(arguments_extra) {
        arguments.push("--quiet".to_string());
    }
    arguments.extend(arguments_extra.iter().cloned());
    arguments
}

fn coverage_cleanup_is_required(arguments: &[String]) -> bool {
    !arguments
        .iter()
        .take_while(|argument| argument.as_str() != "--")
        .any(|argument| matches!(argument.as_str(), "-h" | "--help" | "--no-report"))
}

fn coverage_output_is_explicit(arguments: &[String]) -> bool {
    arguments
        .iter()
        .take_while(|argument| argument.as_str() != "--")
        .any(|argument| {
            matches!(argument.as_str(), "--quiet" | "--verbose")
                || argument.strip_prefix('-').is_some_and(|flags| {
                    !flags.is_empty() && flags.bytes().all(|flag| matches!(flag, b'q' | b'v'))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_tests_cover_the_workspace_and_default_to_quiet() {
        assert_eq!(
            cargo_test_arguments(false, &[]),
            ["test", "--workspace", "--quiet"]
        );
        assert_eq!(
            cargo_test_arguments(true, &["release_sequence".to_string()]),
            ["test", "--workspace", "release_sequence"]
        );
    }

    #[test]
    fn test_coverage_defaults_to_quiet_and_forwards_arguments() {
        assert_eq!(
            coverage_arguments(&["--show-missing-lines".to_string()]),
            ["llvm-cov", "--workspace", "--quiet", "--show-missing-lines"]
        );
    }

    #[test]
    fn test_coverage_preserves_explicit_output_options_before_test_arguments() {
        for option in ["-q", "-v", "-vv", "--quiet", "--verbose"] {
            assert!(coverage_output_is_explicit(&[option.to_string()]));
        }
        assert!(!coverage_output_is_explicit(&[
            "--".to_string(),
            "--verbose".to_string(),
        ]));
    }

    #[test]
    fn test_coverage_cleanup_requires_a_generated_report() {
        assert!(!coverage_cleanup_is_required(&["--help".to_string()]));
        assert!(!coverage_cleanup_is_required(&["--no-report".to_string()]));
        assert!(coverage_cleanup_is_required(&[
            "--".to_string(),
            "--help".to_string(),
        ]));
    }
}
