# shellcheck shell=bash

Describe 'setup.sh'
  setup_setup_script_spec() {
    workdir=$(mktemp -d)
    fakebin="$workdir/bin"
    logfile="$workdir/commands.log"
    mkdir -p "$fakebin"
  }

  cleanup_setup_script_spec() {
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

  BeforeEach 'setup_setup_script_spec'
  AfterEach 'cleanup_setup_script_spec'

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
