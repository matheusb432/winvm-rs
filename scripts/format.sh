#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=scripts/common.sh
. "$script_dir/common.sh"

usage() {
  printf 'usage: format.sh [--check]\n' >&2
}

main() {
  local check=0 repo
  case "${1:-}" in
    '')
      ;;
    --check)
      check=1
      shift
      ;;
    *)
      usage
      return 2
      ;;
  esac
  if [ "$#" -ne 0 ]; then
    usage
    return 2
  fi

  require_command taplo "taplo not found; run \`just setup taplo\`"
  require_command cargo "cargo not found; install the Rust toolchain"

  repo=$(repo_root)
  cd "$repo"
  if [ "$check" = 1 ]; then
    taplo fmt --check
    cargo +"$(cat .rustfmt-nightly)" fmt --check
  else
    taplo fmt
    cargo +"$(cat .rustfmt-nightly)" fmt
  fi
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  main "$@"
fi
