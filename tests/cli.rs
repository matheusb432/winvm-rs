use std::fs;

use assert_cmd::Command;
use predicates::str::contains;
use tempfile::TempDir;

fn winvm() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_winvm-rs"));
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

fn isolated_winvm() -> std::io::Result<(Command, TempDir)> {
    let directory = TempDir::new()?;
    let mut command = winvm();
    command.current_dir(directory.path());
    Ok((command, directory))
}

#[test]
fn version_flag_succeeds() {
    winvm().arg("--version").assert().success();
}

#[test]
fn no_args_fails_with_usage() {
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
        .stdout(contains("send"))
        .stdout(contains("open"));
}

#[test]
fn unknown_command_is_a_usage_error() {
    winvm().arg("bogus").assert().failure().code(2);
}

#[test]
fn create_fails_clearly_when_kvm_is_unavailable() {
    let (mut command, _directory) = isolated_winvm().unwrap();
    command
        .arg("create")
        .env("WINVM_RS_KVM_PATH", "/definitely/not/dev/kvm")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("KVM acceleration unavailable"));
}

#[test]
fn status_fails_clearly_when_docker_is_unavailable() {
    let (mut command, _directory) = isolated_winvm().unwrap();
    command
        .arg("status")
        .env("PATH", "")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("backend tool not found on PATH: docker"));
}

#[test]
fn test_requires_an_artifact_path() {
    winvm().arg("test").assert().failure().code(2);
}

#[test]
fn test_with_missing_artifact_fails_before_backend_work() {
    let (mut command, _directory) = isolated_winvm().unwrap();
    command
        .args(["test", "build/app.exe"])
        .assert()
        .failure()
        .code(1)
        .stderr(contains("artifact not found"));
}

#[test]
fn send_copies_file_and_prints_guest_location_without_backend_work() {
    let directory = TempDir::new().unwrap();
    let source = directory.path().join("app.exe");
    fs::write(&source, "binary").unwrap();
    let shared = directory.path().join("shared");

    winvm()
        .args(["send", source.to_str().unwrap()])
        .current_dir(directory.path())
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
}

#[test]
fn send_without_paths_copies_shared_vm_contents() {
    let directory = TempDir::new().unwrap();
    let default_dir = directory.path().join("shared-vm");
    fs::create_dir_all(&default_dir).unwrap();
    fs::write(default_dir.join("hello.txt"), "hello").unwrap();
    let shared = directory.path().join("shared");

    winvm()
        .arg("send")
        .current_dir(directory.path())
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
}

#[test]
fn send_replaces_existing_file_destination_without_force() {
    let directory = TempDir::new().unwrap();
    let source = directory.path().join("app.exe");
    fs::write(&source, "new").unwrap();
    let shared = directory.path().join("shared");
    fs::create_dir_all(&shared).unwrap();
    fs::write(shared.join("app.exe"), "old").unwrap();

    winvm()
        .args(["send", source.to_str().unwrap()])
        .current_dir(directory.path())
        .env("WINVM_RS_SHARED_DIR", &shared)
        .env("PATH", "")
        .assert()
        .success()
        .stdout(contains("sent app.exe -> Desktop\\Shared\\app.exe"));

    assert_eq!(fs::read_to_string(shared.join("app.exe")).unwrap(), "new");
}

#[test]
fn zero_cpu_configuration_fails_before_backend_work() {
    let (mut command, _directory) = isolated_winvm().unwrap();
    command
        .arg("status")
        .env("WINVM_RS_CPUS", "0")
        .env("PATH", "")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("WINVM_RS_CPUS must be a non-zero number"));
}

#[test]
fn release_artifact_rejects_windows_command_metacharacters() {
    let (mut command, _directory) = isolated_winvm().unwrap();
    command
        .args(["test", "build/app%PATH%.exe"])
        .env("PATH", "")
        .assert()
        .failure()
        .code(1)
        .stderr(contains(
            "artifact name contains Windows command metacharacters",
        ));
}

#[test]
fn broad_storage_directory_configuration_is_rejected() {
    let (mut command, _directory) = isolated_winvm().unwrap();
    command
        .arg("status")
        .env("WINVM_RS_STORAGE_DIR", "/")
        .env("PATH", "")
        .assert()
        .failure()
        .code(1)
        .stderr(contains("invalid storage_dir"));
}
