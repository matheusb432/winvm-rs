# winvm-rs — setup and verify

## Build
- `just build` → `target/release/winvm-rs[.exe]`.
- Toolchain: stable (see `rust-toolchain.toml`). HTTP client is `ureq` (rustls-backed) — no
  system OpenSSL needed on Ubuntu.

## Install
- Ubuntu 24.04 (primary): `./install-winvm-rs.sh`, or `just install`.
- Windows 11 (via Git Bash / MSYS2): `just install`.
- Idempotent: re-running install with an unchanged binary is a no-op.
- Override the target dir with `WINVM_RS_BINDIR` (default `~/.local/bin`).
- Uninstall: `just uninstall` (add `--remove-config` to also delete winvm-rs.toml/secrets — confirms; `--force` to skip the prompt).

## Verify
- `winvm-rs --version` → `winvm-rs 0.1.0`, exit 0.
- `winvm-rs bogus` → unknown-command message, exit 2.
- `just test` → cargo tests + install ShellSpec suite green.

## Optional tooling
- `taplo` for TOML formatting (`cargo install taplo-cli --locked`). `just fmt` no-ops if absent.
