# winvm-rs — setup and verify

## Build
- `just build` → `target/release/winvm-rs[.exe]`.
- Toolchain: stable (see `rust-toolchain.toml`). TLS uses tiberius `rustls` — no system
  OpenSSL needed on Ubuntu. (The skeleton resolved `tiberius 0.12` with the `rustls` feature,
  pulling `tokio-rustls`; no vendored-openssl.)

## Install
- Windows: `just install` (scripts/install.ps1) or `scoop install ./winvm-rs.json`.
- Ubuntu 24.04: `./install-winvm-rs.sh` (requires pwsh 7).
- Idempotent: re-running install with an unchanged binary is a no-op.
- Uninstall: `just uninstall` (add `-RemoveConfig` to also delete winvm-rs.toml/secrets — confirms).

## Verify
- `winvm-rs --version` → `winvm-rs 0.1.0`, exit 0.
- `winvm-rs bogus` → unknown-command message, exit 2.
- `just test` → cargo tests + install Pester suite green.

## Optional tooling
- `taplo` for TOML formatting (`cargo install taplo-cli --locked`). `just fmt` no-ops if absent.
