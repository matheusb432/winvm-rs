# shellcheck shell=bash

Describe 'repo workflow scripts'
  setup_workflow_script_spec() {
    workdir=$(mktemp -d)
    fakebin="$workdir/bin"
    logfile="$workdir/commands.log"
    mkdir -p "$fakebin"
  }

  cleanup_workflow_script_spec() {
    rm -rf "$workdir"
  }

  write_fake_tool() {
    tool=$1
    cat >"$fakebin/$tool" <<'SH'
#!/usr/bin/env sh
name=${0##*/}
printf '%s' "$name" >> "$WINVM_RS_TEST_LOG"
for arg in "$@"; do
  printf ' %s' "$arg" >> "$WINVM_RS_TEST_LOG"
done
printf '\n' >> "$WINVM_RS_TEST_LOG"
exit 0
SH
    chmod +x "$fakebin/$tool"
  }

  write_fake_release_bin() {
    bin=$1
    mkdir -p "$(dirname "$bin")"
    cat >"$bin" <<'SH'
#!/usr/bin/env sh
printf 'winvm-rs' >> "$WINVM_RS_TEST_LOG"
for arg in "$@"; do
  printf ' %s' "$arg" >> "$WINVM_RS_TEST_LOG"
done
printf '\n' >> "$WINVM_RS_TEST_LOG"
exit 0
SH
    chmod +x "$bin"
  }

  BeforeEach 'setup_workflow_script_spec'
  AfterEach 'cleanup_workflow_script_spec'

  It 'checks Rust and TOML formatting'
    write_fake_tool taplo
    write_fake_tool cargo
    PATH="$fakebin:$PATH"
    WINVM_RS_TEST_LOG="$logfile"
    export PATH WINVM_RS_TEST_LOG

    When run command bash scripts/format.sh --check

    The status should be success
    The contents of file "$logfile" should equal "$(printf '%s\n' \
      'taplo fmt --check' \
      "cargo +$(cat .rustfmt-nightly) fmt --check")"
  End

  It 'runs cargo tests before ShellSpec'
    write_fake_tool cargo
    write_fake_tool shellspec
    PATH="$fakebin:$PATH"
    WINVM_RS_TEST_LOG="$logfile"
    export PATH WINVM_RS_TEST_LOG

    When run command bash scripts/test.sh

    The status should be success
    The contents of file "$logfile" should equal "$(printf '%s\n' \
      'cargo test' \
      'shellspec')"
  End

  It 'runs the release binary with forwarded args'
    bin="$workdir/release/winvm-rs"
    write_fake_release_bin "$bin"
    WINVM_RS_RELEASE_BIN="$bin"
    WINVM_RS_TEST_LOG="$logfile"
    export WINVM_RS_RELEASE_BIN WINVM_RS_TEST_LOG

    When run command bash scripts/run.sh status --json

    The status should be success
    The contents of file "$logfile" should equal 'winvm-rs status --json'
  End

  It 'installs taplo through cargo when taplo is absent'
    write_fake_tool cargo
    PATH="$fakebin:/usr/bin:/bin"
    WINVM_RS_TEST_LOG="$logfile"
    export PATH WINVM_RS_TEST_LOG

    When run command bash scripts/setup.sh --taplo

    The status should be success
    The contents of file "$logfile" should equal 'cargo install taplo-cli --locked'
  End
End
