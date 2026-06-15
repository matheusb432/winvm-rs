# winvm-rs

Spin up a lean Windows 11 VM from Linux to test release builds of desktop apps.

## Status: skeleton

clap-derive CLI surface only (one placeholder `hello` command). The VM backend provider is
not yet selected; implement real commands in `src/` once it is.

## Requirements

`just`, the Rust toolchain (`cargo`), and ShellSpec (for the install suite). Linux-first; the
binary lands in `~/.local/bin`. No PowerShell.

ShellSpec install (user-local):

```sh
git clone --depth 1 https://github.com/shellspec/shellspec ~/.local/lib/shellspec
ln -sfn ~/.local/lib/shellspec/shellspec ~/.local/bin/shellspec
```

## Build & Install

```sh
just build        # cargo build --release -> target/release/winvm-rs[.exe]
just install      # idempotent: build + place on PATH (Linux; Windows via Git Bash)
just uninstall    # remove the binary (--remove-config also deletes config; confirms)
just test         # cargo test + install ShellSpec suite
```

On Ubuntu, `./install-winvm-rs.sh` additionally ensures `~/.local/bin` is on your `PATH`.
Override the install directory with `WINVM_RS_BINDIR`.

## Layout

- `src/` - `lib.rs` (`Cli`/`Command` clap structs + `run()`), `main.rs` (thin entrypoint). `tests/cli.rs` (assert_cmd behavior tests).
- `scripts/install.sh` - idempotent install/uninstall library (unit-tested by `spec/install_spec.sh`). `install-winvm-rs.sh` (Ubuntu PATH bootstrap).
- `spec/` - ShellSpec suite (`.shellspec`, `spec_helper.sh`). `taplo.toml`, `.agents/skills/` (repo-local skills only — global Rust skills are referenced in AGENTS.md, not vendored), `docs/`.
