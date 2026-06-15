# Runbook — update the global winvm-rs shim

`winvm-rs` is a build-from-source CLI; the installed binary must be refreshed after engine changes.

## Ubuntu 24.04 (primary)
- First time: `./install-winvm-rs.sh` (also ensures `~/.local/bin` is on PATH).
- After a rebuild: `just update` (rebuilds, copies into the installed path).

## Windows 11 (via Git Bash / MSYS2)
- First time: `just install`.
- After a rebuild: `just update`.

## Uninstall
- `just uninstall` removes the binary. `just uninstall --remove-config` also deletes
  `winvm-rs.toml`/`winvm-rs.secrets.toml` in the current directory — this is destructive and confirms
  unless `--force`.
