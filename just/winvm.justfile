set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set working-directory := '..'

# Spin up the Windows VM (create or start) and open the web viewer to use it.
vm:
    cargo run --quiet -p xtask -- run -- open

# Print the winvm-rs command reference.
help:
    cargo run --quiet -p xtask -- run -- --help

# Build the release binary at target/release/winvm-rs[.exe].
build:
    cargo run --quiet -p xtask -- build

# Format Rust and TOML.
fmt:
    cargo run --quiet -p xtask -- fmt

# Check Rust and TOML formatting and enforce clippy (deny-on-warnings).
fmt-check:
    cargo run --quiet -p xtask -- fmt --check

# Run formatting, lint, and architecture checks.
check:
    cargo run --quiet -p xtask -- check

# Run tests, or collect quiet Rust coverage while forwarding cargo-llvm-cov arguments.
test *args:
    cargo run --quiet -p xtask -- test {{ args }}

# Run the release binary, building it first when missing.
run *args:
    cargo run --quiet -p xtask -- run -- {{ args }}

# Install or refresh the binary on PATH (Linux; Windows via Git Bash).
install:
    cargo run --quiet -p xtask -- install

# Remove the installed binary. Add --remove-config to also delete winvm-rs.toml/secrets.
uninstall *args:
    cargo run --quiet -p xtask -- uninstall {{ args }}

# Rebuild and refresh the installed binary in place.
update:
    cargo run --quiet -p xtask -- update
