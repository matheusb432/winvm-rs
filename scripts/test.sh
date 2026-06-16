#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=scripts/common.sh
. "$script_dir/common.sh"

main() {
  local repo
  require_command cargo "cargo not found; install the Rust toolchain"
  require_command shellspec "shellspec not found; run \`just setup shellspec\`"

  repo=$(repo_root)
  cd "$repo"
  cargo test "$@"
  shellspec
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  main "$@"
fi
