# winvm-rs

A Rust CLI. (One-line description.)

## Status: skeleton

CLI surface + exit-code contract only. Implement commands in `src/`.

## Requirements

`just`, PowerShell 7 (`pwsh`), the Rust toolchain (`cargo`). scoop (Windows) or `~/.local/bin` (Ubuntu).

## Build & Install

```bash
just build        # cargo build --release -> target/release/winvm-rs[.exe]
just install      # idempotent: build + place on PATH (Windows + Ubuntu)
just uninstall    # remove the binary (-RemoveConfig also deletes config; confirms)
just test         # cargo test + install Pester suite
```

## Layout

- `src/` - `lib.rs` (`run()` + `ExitCode`), `main.rs` (thin entrypoint).
- `scripts/install.ps1` (+ tests) - idempotent install/uninstall. `install-winvm-rs.sh` (Ubuntu), `winvm-rs.json` (scoop).
- `_lib.ps1`, `taplo.toml`, `.agents/skills/` (repo-local skills only — global Rust skills are referenced in AGENTS.md, not vendored), `docs/`.
