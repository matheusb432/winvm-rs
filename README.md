# winvm-rs

Spin up a lean Windows 11 VM from Linux to test release builds of desktop apps.

## Status: command surface + provider seam (no automation yet)

Backend selected — **dockur/windows** (Docker + KVM), Win11 LTSC by default (ADR-0001). The clap
surface exposes the VM lifecycle — `create` / `up` / `down` / `status` / `test` — over a
backend-agnostic `Provider` seam; the dockur adapter is a skeleton (each command reports "not yet
implemented", exit 1). Provider automation (docker lifecycle, golden-disk reset, run-the-build) is
the next handoff. Running the VM, once implemented, will need Docker + `/dev/kvm` on the host.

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

- `src/` - `lib.rs` (`Cli`/`Command` clap structs + `run()` dispatch), `provider.rs` (the
  backend-agnostic `Provider` seam: trait + `VmStatus` / `ProviderError` / `VmConfig` / `WinVersion`),
  `provider/dockur.rs` (the dockur adapter skeleton), `main.rs` (thin entrypoint). `tests/cli.rs` (assert_cmd behavior tests).
- `docs/adr/` - architecture decision records (ADR-0001: VM backend = dockur/windows).
- `scripts/install.sh` - idempotent install/uninstall library (unit-tested by `spec/install_spec.sh`). `install-winvm-rs.sh` (Ubuntu PATH bootstrap).
- `spec/` - ShellSpec suite (`.shellspec`, `spec_helper.sh`). `taplo.toml`, `.agents/skills/` (repo-local skills only — global Rust skills are referenced in AGENTS.md, not vendored), `docs/`.
