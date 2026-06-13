# winvm-rs

Spin up a lean Windows 11 VM from Linux to test release builds of desktop apps.

## Status: skeleton

clap-derive CLI surface only (one placeholder `hello` command). The VM backend provider is
not yet selected; implement real commands in `src/` once it is.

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

- `src/` - `lib.rs` (`Cli`/`Command` clap structs + `run()`), `main.rs` (thin entrypoint). `tests/cli.rs` (assert_cmd behavior tests).
- `scripts/install.ps1` (+ tests) - idempotent install/uninstall. `install-winvm-rs.sh` (Ubuntu), `winvm-rs.json` (scoop).
- `_lib.ps1`, `taplo.toml`, `.agents/skills/` (repo-local skills only — global Rust skills are referenced in AGENTS.md, not vendored), `docs/`.
