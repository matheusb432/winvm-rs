use anyhow::Result;
use xtk_test::{OutputPath, Run, Test, TestCountDiscovery, surface};

use crate::{
    cli::{TestArguments, TestCommand},
    process,
    task::Step,
};

pub(super) fn run(arguments: &TestArguments) -> Result<()> {
    if let Some(TestCommand::Coverage(coverage)) = &arguments.command {
        return run_coverage(&coverage.arguments_extra);
    }

    run_tests(
        &arguments.cargo_arguments,
        arguments.verbose,
        arguments.json,
    )
}

fn run_tests(cargo_arguments: &[String], verbose: bool, json: bool) -> Result<()> {
    Run::try_new("test", tests(cargo_arguments, verbose)?)?
        .verbose(verbose)
        .json(json)
        .output_path(OutputPath::default())
        .execute()?;
    Ok(())
}

fn tests(cargo_arguments: &[String], verbose: bool) -> Result<Vec<Test>> {
    let emits_summary = cargo_test_emits_summary(cargo_arguments);
    let test = Test::try_new(
        "cargo",
        if emits_summary {
            surface::CARGO
        } else {
            surface::OPAQUE
        },
        "cargo",
    )?
    .args(cargo_test_arguments(verbose, cargo_arguments));
    let test = if emits_summary {
        test.test_count_discovery(TestCountDiscovery::CARGO_TEST_HARNESS)
            .verbose_arguments(["--", "--nocapture"])
    } else {
        test
    };
    Ok(vec![test])
}

fn cargo_test_arguments(verbose: bool, arguments_extra: &[String]) -> Vec<String> {
    let mut arguments = vec!["test".to_string()];
    if !cargo_package_scope_is_explicit(arguments_extra) {
        arguments.push("--workspace".to_string());
    }
    if arguments_extra.is_empty() && !verbose {
        arguments.push("--quiet".to_string());
    }
    arguments.extend(arguments_extra.iter().cloned());
    arguments
}

fn cargo_package_scope_is_explicit(arguments: &[String]) -> bool {
    arguments
        .iter()
        .take_while(|argument| argument.as_str() != "--")
        .any(|argument| {
            matches!(
                argument.as_str(),
                "-p" | "--package" | "--workspace" | "--all" | "--manifest-path"
            ) || argument.starts_with("-p=")
                || argument.starts_with("--package=")
                || argument.starts_with("--manifest-path=")
        })
}

fn cargo_test_emits_summary(arguments: &[String]) -> bool {
    !arguments.iter().any(|argument| {
        matches!(
            argument.as_str(),
            "-h" | "--help" | "--list" | "--no-run" | "--version"
        )
    })
}

fn run_coverage(arguments_extra: &[String]) -> Result<()> {
    process::run_step(&coverage_step(arguments_extra))?;
    if coverage_cleanup_is_required(arguments_extra) {
        process::run_step(&Step::new(
            "clean coverage artifacts",
            "cargo",
            ["clean", "--target-dir", "target/llvm-cov-target"],
        ))?;
    }
    Ok(())
}

fn coverage_step(arguments_extra: &[String]) -> Step {
    let mut arguments = vec!["llvm-cov".to_string()];
    if !cargo_package_scope_is_explicit(arguments_extra) {
        arguments.push("--workspace".to_string());
    }
    if !coverage_output_is_explicit(arguments_extra) {
        arguments.push("--quiet".to_string());
    }
    Step::new("test coverage", "cargo", arguments).with_arguments(arguments_extra.iter().cloned())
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
    fn cargo_arguments_default_to_a_quiet_workspace() {
        assert_eq!(
            cargo_test_arguments(false, &[]),
            ["test", "--workspace", "--quiet"]
        );
        assert_eq!(cargo_test_arguments(true, &[]), ["test", "--workspace"]);
    }

    #[test]
    fn cargo_arguments_preserve_package_and_test_selection() {
        assert_eq!(
            cargo_test_arguments(false, &["--package".to_string(), "xtask".to_string()]),
            ["test", "--package", "xtask"]
        );
        assert_eq!(
            cargo_test_arguments(false, &["release_sequence".to_string()]),
            ["test", "--workspace", "release_sequence"]
        );
    }

    #[test]
    fn cargo_execution_only_modes_do_not_require_a_summary() {
        for argument in ["--help", "--list", "--no-run", "--version"] {
            assert!(!cargo_test_emits_summary(&[argument.to_string()]));
        }
        assert!(cargo_test_emits_summary(&["release_sequence".to_string()]));
    }

    #[test]
    fn test_coverage_defaults_to_quiet_and_forwards_arguments() {
        assert_eq!(
            coverage_step(&["--show-missing-lines".to_string()]),
            Step::new(
                "test coverage",
                "cargo",
                ["llvm-cov", "--workspace", "--quiet", "--show-missing-lines"],
            )
        );
    }

    #[test]
    fn test_coverage_preserves_an_explicit_package_scope() {
        assert_eq!(
            coverage_step(&["--package=xtask".to_string()]),
            Step::new(
                "test coverage",
                "cargo",
                ["llvm-cov", "--quiet", "--package=xtask"],
            )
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
