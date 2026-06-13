# Runbook — update the global winvm-rs shim

`winvm-rs` is a build-from-source CLI; the installed binary must be refreshed after engine changes.

## Windows (scoop)
- First time: `just install` (or `scoop install ./winvm-rs.json`).
- After a rebuild: `just update` (rebuilds, copies into the installed path). Avoid
  `scoop update`, which self-updates scoop + re-syncs all buckets on a timer.

## Ubuntu 24.04
- First time: `./install-winvm-rs.sh`.
- After a rebuild: `just update`.

## Uninstall
- `just uninstall` removes the binary. `just uninstall -RemoveConfig` also deletes
  `winvm-rs.toml`/`winvm-rs.secrets.toml` in the current directory — this is destructive and confirms
  unless `-Force`.
