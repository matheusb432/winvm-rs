use assert_cmd::cargo::cargo_bin_cmd;
use predicates::str::contains;

#[test]
fn help_and_invalid_home_work_without_a_display_or_vm() {
    cargo_bin_cmd!("winvm-gui")
        .arg("--help")
        .assert()
        .success()
        .stdout(contains("--home"))
        .stdout(contains("Native viewer"));
    cargo_bin_cmd!("winvm-gui")
        .args(["--home", "relative"])
        .assert()
        .failure()
        .stderr(contains("absolute directory"));
    cargo_bin_cmd!("winvm-gui")
        .arg("--password")
        .assert()
        .code(2)
        .stderr(contains("unexpected argument"));
}
