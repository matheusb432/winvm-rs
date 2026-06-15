//! Behavior tests: run the built binary and assert stdout / stderr / exit codes (assert_cmd).
//! Exit-code contract (AGENTS.md): 0 success, 1 internal error, 2 usage/bad args (clap).

use assert_cmd::Command;
use predicates::str::contains;

fn winvm() -> Command {
    Command::cargo_bin("winvm-rs").unwrap()
}

#[test]
fn version_flag_succeeds() {
    winvm().arg("--version").assert().success();
}

#[test]
fn no_args_fails_with_usage() {
    // arg_required_else_help -> clap prints help and exits 2 (usage).
    winvm().assert().failure().code(2);
}

#[test]
fn help_lists_the_lifecycle_commands() {
    winvm()
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("create"))
        .stdout(contains("up"))
        .stdout(contains("down"))
        .stdout(contains("status"))
        .stdout(contains("test"));
}

#[test]
fn unknown_command_is_a_usage_error() {
    winvm().arg("bogus").assert().failure().code(2);
}

#[test]
fn create_dispatches_to_provider_but_is_unimplemented() {
    // The surface + seam are wired; provider automation is the next handoff.
    winvm()
        .arg("create")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("not yet implemented: create"));
}

#[test]
fn status_dispatches_to_provider_but_is_unimplemented() {
    winvm()
        .arg("status")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("not yet implemented: status"));
}

#[test]
fn test_requires_an_artifact_path() {
    // `test` has a required positional; omitting it is a usage error.
    winvm().arg("test").assert().failure().code(2);
}

#[test]
fn test_with_artifact_dispatches_but_is_unimplemented() {
    winvm()
        .args(["test", "build/app.exe"])
        .assert()
        .failure()
        .code(1)
        .stderr(contains("not yet implemented: test"));
}
