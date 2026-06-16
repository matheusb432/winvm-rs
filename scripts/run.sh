#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=scripts/common.sh
. "$script_dir/common.sh"

main() {
  local repo bin
  repo=$(repo_root)
  bin=$(release_bin_path)
  if [ ! -x "$bin" ]; then
    require_command cargo "cargo not found; install the Rust toolchain"
    cargo build --release --manifest-path "$repo/Cargo.toml"
  fi
  exec "$bin" "$@"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  main "$@"
fi
