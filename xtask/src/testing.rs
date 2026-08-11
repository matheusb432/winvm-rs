use anyhow::Result;
use xtk_test::{OutputPath, Run, Test, TestCountDiscovery, surface};

use crate::{
    cli::{TestArguments, TestCommand},
    process,
    task::Step,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TestSelection {
    Repository,
    Cargo,
}

impl TestSelection {
    fn from_cargo_arguments(arguments: &[String]) -> Self {
        if arguments.is_empty() {
            Self::Repository
        } else {
            Self::Cargo
        }
    }

    const fn scope(self) -> &'static str {
        match self {
            Self::Repository => "test",
            Self::Cargo => "cargo",
        }
    }
}

pub(super) fn run(arguments: &TestArguments) -> Result<()> {
    if let Some(TestCommand::Coverage(coverage)) = &arguments.command {
        return run_coverage(&coverage.arguments_extra);
    }

    let selection = TestSelection::from_cargo_arguments(&arguments.cargo_args);
    let mut tests = vec![
        Test::try_new("cargo", surface::CARGO, "cargo")?
            .args(cargo_test_arguments(
                arguments.verbose,
                &arguments.cargo_args,
            ))
            .test_count_discovery(TestCountDiscovery::CARGO_TEST_HARNESS),
    ];
    if selection == TestSelection::Repository {
        tests.push(Test::try_new("shellspec", surface::OPAQUE, "shellspec")?);
    }
    Run::try_new(selection.scope(), tests)?
        .verbose(arguments.verbose)
        .json(arguments.json)
        .output_path(OutputPath::default())
        .execute()?;
    Ok(())
}

fn cargo_test_arguments(verbose: bool, arguments_extra: &[String]) -> Vec<String> {
    let mut arguments = vec!["test".to_string()];
    if arguments_extra.is_empty() {
        arguments.push("--workspace".to_string());
        if !verbose {
            arguments.push("--quiet".to_string());
        }
    }
    arguments.extend(arguments_extra.iter().cloned());
    arguments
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
    let mut step = Step::new("test coverage", "cargo", ["llvm-cov", "--workspace"]);
    if !coverage_output_is_explicit(arguments_extra) {
        step = step.with_arguments(["--quiet"]);
    }
    step.with_arguments(arguments_extra.iter().cloned())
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
    fn repository_tests_cover_the_workspace_and_default_to_quiet() {
        assert_eq!(
            cargo_test_arguments(false, &[]),
            ["test", "--workspace", "--quiet"]
        );
        assert_eq!(cargo_test_arguments(true, &[]), ["test", "--workspace"]);
    }

    #[test]
    fn cargo_arguments_preserve_native_package_target_and_test_selection() {
        assert_eq!(
            cargo_test_arguments(false, &["--package".to_string(), "xtask".to_string()]),
            ["test", "--package", "xtask"]
        );
        assert_eq!(
            cargo_test_arguments(false, &["release_sequence".to_string()]),
            ["test", "release_sequence"]
        );
    }

    #[test]
    fn cargo_arguments_select_only_the_cargo_suite() {
        assert_eq!(
            TestSelection::from_cargo_arguments(&[]),
            TestSelection::Repository
        );
        assert_eq!(
            TestSelection::from_cargo_arguments(&["--package".to_string()]),
            TestSelection::Cargo
        );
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
