//! Behavior tests: run the built binary and assert stdout / stderr / exit codes (assert_cmd).
//! Exit-code contract (AGENTS.md): 0 success, 1 internal error, 2 usage/bad args (clap).

use assert_cmd::Command;
use predicates::str::contains;

fn winvm() -> Command {
    let mut cmd = Command::cargo_bin("winvm-rs").unwrap();
    for key in [
        "WINVM_RS_CONFIG",
        "WINVM_RS_VERSION",
        "WINVM_RS_RAM",
        "WINVM_RS_CPUS",
        "WINVM_RS_DISK",
        "WINVM_RS_NAME",
        "WINVM_RS_STORAGE_DIR",
        "WINVM_RS_SHARED_DIR",
        "WINVM_RS_OEM_DIR",
        "WINVM_RS_GOLDEN_DIR",
        "WINVM_RS_KVM_PATH",
        "WINVM_RS_WEB_PORT",
        "WINVM_RS_RDP_PORT",
        "WINVM_RS_READINESS_TIMEOUT_SECS",
        "WINVM_RS_TEST_TIMEOUT_SECS",
    ] {
        cmd.env_remove(key);
    }
    cmd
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
fn create_fails_clearly_when_kvm_is_unavailable() {
    winvm()
        .arg("create")
        .env("WINVM_RS_KVM_PATH", "/definitely/not/dev/kvm")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("KVM acceleration unavailable"));
}

#[test]
fn status_fails_clearly_when_docker_is_unavailable() {
    winvm()
        .arg("status")
        .env("PATH", "")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("backend tool not found on PATH: docker"));
}

#[test]
fn test_requires_an_artifact_path() {
    // `test` has a required positional; omitting it is a usage error.
    winvm().arg("test").assert().failure().code(2);
}

#[test]
fn test_with_missing_artifact_fails_before_backend_work() {
    winvm()
        .args(["test", "build/app.exe"])
        .assert()
        .failure()
        .code(1)
        .stderr(contains("artifact not found"));
}
