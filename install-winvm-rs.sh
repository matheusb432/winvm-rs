#!/usr/bin/env bash
# Ubuntu installer: build + place winvm-rs via xtask, then ensure ~/.local/bin is on PATH.
set -euo pipefail
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bindir="${HOME}/.local/bin"

cargo run --quiet --manifest-path "$repo/Cargo.toml" -p xtask -- install

case ":$PATH:" in
  *":$bindir:"*) ;;
  *) echo "export PATH=\"$bindir:\$PATH\"" >> "${HOME}/.bashrc"
     echo "Added $bindir to PATH in ~/.bashrc (open a new shell)." ;;
esac
echo "winvm-rs installed: $(command -v winvm-rs || echo "$bindir/winvm-rs (reopen shell)")"
