#!/usr/bin/env bash
set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=scripts/common.sh
. "$script_dir/common.sh"

usage() {
  cat >&2 <<'USAGE'
usage: setup.sh [--tools | --taplo | --shellspec | --bootstrap]

Without arguments, installs required repo tools and refreshes the Claude skill bridge.
USAGE
}

install_taplo() {
  local cargo_bin=${WINVM_RS_CARGO:-cargo}
  if command -v taplo >/dev/null 2>&1; then
    printf 'taplo already installed: %s\n' "$(command -v taplo)"
    return 0
  fi
  require_command "$cargo_bin" "cargo not found; install the Rust toolchain"
  "$cargo_bin" install taplo-cli --locked
}

install_shellspec() {
  local git_bin=${WINVM_RS_GIT:-git}
  if command -v shellspec >/dev/null 2>&1; then
    printf 'shellspec already installed: %s\n' "$(command -v shellspec)"
    return 0
  fi
  require_command "$git_bin" "git not found; install git to fetch ShellSpec"
  mkdir -p "$HOME/.local/lib" "$HOME/.local/bin"
  if [ -d "$HOME/.local/lib/shellspec/.git" ]; then
    "$git_bin" -C "$HOME/.local/lib/shellspec" pull --ff-only
  else
    "$git_bin" clone --depth 1 https://github.com/shellspec/shellspec "$HOME/.local/lib/shellspec"
  fi
  ln -sfn "$HOME/.local/lib/shellspec/shellspec" "$HOME/.local/bin/shellspec"
}

bootstrap_skill_bridge() {
  local repo
  repo=$(repo_root)
  mkdir -p "$repo/.claude"
  ln -sfn ../.agents/skills "$repo/.claude/skills"
  printf 'linked .claude/skills -> .agents/skills\n'
}

install_tools() {
  install_taplo
  install_shellspec
}

main() {
  if [ "$#" -gt 1 ]; then
    usage
    return 2
  fi
  case "${1:---all}" in
    --all)
      install_tools
      bootstrap_skill_bridge
      ;;
    --tools)
      install_tools
      ;;
    --taplo)
      install_taplo
      ;;
    --shellspec)
      install_shellspec
      ;;
    --bootstrap)
      bootstrap_skill_bridge
      ;;
    -h | --help)
      usage
      ;;
    *)
      usage
      return 2
      ;;
  esac
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  main "$@"
fi
