#![cfg(test)]

//! Behavior tests: run the built binary and assert stdout / stderr / exit codes (`assert_cmd`).
//! Exit-code contract (AGENTS.md): 0 success, 1 internal error, 2 usage/bad args (clap).

use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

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

fn temp_root() -> PathBuf {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("winvm-rs-cli-test-{now}"))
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
        .stdout(contains("test"))
        .stdout(contains("send"));
}

#[test]
fn forced_color_help_uses_cargo_palette() {
    // CLICOLOR_FORCE makes anstream emit ANSI off-TTY; "36m" pins the cargo-style
    // cyan literals (clap-cargo CLAP_STYLING), not just any coloring.
    winvm()
        .arg("--help")
        .env("CLICOLOR_FORCE", "1")
        .assert()
        .success()
        .stdout(contains("\u{1b}["))
        .stdout(contains("36m"));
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

#[test]
fn send_copies_file_and_prints_guest_location_without_backend_work() {
    let root = temp_root();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("app.exe");
    fs::write(&source, "binary").unwrap();
    let shared = root.join("shared");

    winvm()
        .args(["send", source.to_str().unwrap()])
        .env("WINVM_RS_SHARED_DIR", &shared)
        .env("PATH", "")
        .assert()
        .success()
        .stdout(contains("sent app.exe -> Desktop\\Shared\\app.exe"))
        .stdout(contains("guest root: \\\\host.lan\\Data"));

    assert_eq!(
        fs::read_to_string(shared.join("app.exe")).unwrap(),
        "binary"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn send_without_paths_copies_shared_vm_contents() {
    let root = temp_root();
    let default_dir = root.join("shared-vm");
    fs::create_dir_all(&default_dir).unwrap();
    fs::write(default_dir.join("hello.txt"), "hello").unwrap();
    let shared = root.join("shared");

    winvm()
        .arg("send")
        .current_dir(&root)
        .env("WINVM_RS_SHARED_DIR", &shared)
        .env("PATH", "")
        .assert()
        .success()
        .stdout(contains("sent hello.txt -> Desktop\\Shared\\hello.txt"));

    assert_eq!(
        fs::read_to_string(shared.join("hello.txt")).unwrap(),
        "hello"
    );
    assert!(!shared.join("shared-vm").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn send_replaces_existing_file_destination_without_force() {
    let root = temp_root();
    fs::create_dir_all(&root).unwrap();
    let source = root.join("app.exe");
    fs::write(&source, "new").unwrap();
    let shared = root.join("shared");
    fs::create_dir_all(&shared).unwrap();
    fs::write(shared.join("app.exe"), "old").unwrap();

    winvm()
        .args(["send", source.to_str().unwrap()])
        .env("WINVM_RS_SHARED_DIR", &shared)
        .env("PATH", "")
        .assert()
        .success()
        .stdout(contains("sent app.exe -> Desktop\\Shared\\app.exe"));

    assert_eq!(fs::read_to_string(shared.join("app.exe")).unwrap(), "new");
    fs::remove_dir_all(root).unwrap();
}
