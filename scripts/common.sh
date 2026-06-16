#!/usr/bin/env bash
# Shared shell helpers for winvm-rs repo scripts. Source-only: no side effects on load.

repo_root() {
  local script_dir
  script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  printf '%s' "$script_dir"
}

cli_exe_suffix() {
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) printf '.exe' ;;
    *) printf '' ;;
  esac
}

cli_bin_name() { printf 'winvm-rs%s' "$(cli_exe_suffix)"; }
cli_bindir() { printf '%s' "${WINVM_RS_BINDIR:-$HOME/.local/bin}"; }

release_bin_path() {
  if [ -n "${WINVM_RS_RELEASE_BIN:-}" ]; then
    printf '%s' "$WINVM_RS_RELEASE_BIN"
  else
    printf '%s/target/release/%s' "$(repo_root)" "$(cli_bin_name)"
  fi
}

require_command() {
  local tool=$1 message=${2:-}
  if command -v "$tool" >/dev/null 2>&1; then
    return 0
  fi
  if [ -n "$message" ]; then
    printf '%s\n' "$message" >&2
  else
    printf '%s not found on PATH\n' "$tool" >&2
  fi
  return 127
}
