set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set working-directory := '..'

# Spin up the Windows VM (create or start) and open the web viewer to use it.
vm:
    just winvm run open

# Print the winvm-rs command reference.
help:
    just winvm run --help

# Build the release binary at target/release/winvm-rs[.exe].
build:
    cargo build --release

# Format Rust, TOML, and Markdown.
fmt:
    taplo fmt
    toolchain="$(tr -d '\r\n' < .rustfmt-nightly)"; cargo +"$toolchain" fmt
    rumdl fmt .

# Check Rust, TOML, and Markdown formatting without writing.
fmt-check:
    taplo fmt --check
    toolchain="$(tr -d '\r\n' < .rustfmt-nightly)"; cargo +"$toolchain" fmt --check
    rumdl fmt --check .

# Run Clippy across every workspace target with warnings denied.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Run formatting, lint, ast-grep, and architecture checks.
check:
    just winvm fmt-check
    just winvm lint
    ast-grep scan
    just winvm check-architecture

# Enforce application, infrastructure, and process-root dependency direction.
check-architecture:
    cargo run --quiet -p xtask -- check-architecture

# Run tests, or collect quiet Rust coverage while forwarding cargo-llvm-cov arguments.
test *args:
    cargo run --quiet -p xtask -- test {{ args }}

# Run the release binary, building it first when missing.
run *args:
    cargo run --quiet --release --package winvm-rs -- {{ args }}

# Install or refresh the binary on PATH (Linux; Windows via Git Bash).
install:
    cargo run --quiet -p xtask -- install

# Remove the installed binary. Add --remove-config to also delete winvm-rs.toml/secrets.
uninstall *args:
    cargo run --quiet -p xtask -- uninstall {{ args }}

# Rebuild and refresh the installed binary in place.
update:
    just winvm install
