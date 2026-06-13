set shell := ["pwsh", "-NoLogo", "-NoProfile", "-Command"]

_binname := if os() == "windows" { "winvm-rs.exe" } else { "winvm-rs" }
_bin := justfile_directory() / "target" / "release" / _binname
_install := justfile_directory() / "scripts" / "install.ps1"
_manifest := justfile_directory() / "winvm-rs.json"

_default:
    @just --list --unsorted

# Print the winvm-rs command reference.
help: _preflight
    @& "{{_bin}}" --help

# ============ build / install ============

# Build the release binary at target/release/winvm-rs[.exe].
[group('build')]
build:
    cargo build --release

# Build only if the binary is missing (preflight for run recipes).
_preflight:
    if (-not (Test-Path "{{_bin}}")) { cargo build --release }

# Idempotent install: build + place the binary/shim on PATH (Windows + Ubuntu).
[group('build')]
install:
    & "{{_install}}" -Action install

# Remove the installed binary/shim. Add -RemoveConfig to also delete winvm-rs.toml/secrets (confirms).
[group('build')]
uninstall *args:
    & "{{_install}}" -Action uninstall {{args}}

# Rebuild and refresh the installed binary in place (no re-link).
[group('build')]
update: build
    @& "{{_install}}" -Action install

# ============ quality ============

# cargo tests + the install Pester suite.
[group('quality')]
test: _preflight
    cargo test
    Invoke-Pester -Path "{{justfile_directory()}}/scripts/install.Tests.ps1" -CI

# Format all TOML with taplo (no-op if taplo is absent).
[group('quality')]
fmt:
    if (Get-Command taplo -ErrorAction SilentlyContinue) { taplo fmt } else { Write-Warning "taplo not installed; skipping" }

# Check TOML formatting without writing.
[group('quality')]
fmt-check:
    if (Get-Command taplo -ErrorAction SilentlyContinue) { taplo fmt --check } else { Write-Warning "taplo not installed; skipping" }
