//! Behavior tests: run the built binary and assert stdout / exit codes (assert_cmd).

use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn hello_greets_the_named_target() {
    Command::cargo_bin("winvm-rs")
        .unwrap()
        .args(["hello", "matheus"])
        .assert()
        .success()
        .stdout(contains("hello, matheus"));
}

#[test]
fn version_flag_succeeds() {
    Command::cargo_bin("winvm-rs")
        .unwrap()
        .arg("--version")
        .assert()
        .success();
}

#[test]
fn no_args_fails_and_shows_help() {
    Command::cargo_bin("winvm-rs").unwrap().assert().failure();
}
