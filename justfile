set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set positional-arguments

_default:
    @just --list --unsorted

# Build the release CLI.
[group('build')]
build:
    cargo build --release -p winvm-rs

# Build the native console viewer.
[group('build')]
build-gui:
    cargo build --release -p winvm-gui

# Install the native console viewer beside the CLI.
[group('build')]
install-gui *args:
    cargo install --path crates/winvm-gui --root "${WINVM_RS_INSTALL_ROOT:-$HOME/.local}" --force "$@"

# Converge developer tools, then hydrate the checkout.
[group('build')]
bootstrap *args:
    mise bootstrap --yes "$@"

# Fetch dependencies and refresh the generated Claude skill bridge.
[group('build')]
setup *args:
    cargo fetch "$@"
    mkdir -p .claude
    ln -sfn ../.agents/skills .claude/skills

# Install the CLI under WINVM_RS_INSTALL_ROOT or ~/.local.
[group('build')]
install *args:
    cargo install --path crates/winvm-cli --root "${WINVM_RS_INSTALL_ROOT:-$HOME/.local}" --force "$@"

# Refresh the installed CLI.
[group('build')]
update *args:
    just install "$@"

# Remove the Cargo-managed CLI installation.
[group('build')]
uninstall *args:
    cargo uninstall --root "${WINVM_RS_INSTALL_ROOT:-$HOME/.local}" winvm-rs "$@"

# Verify the checkout and build release artifacts.
[group('build')]
ship: check test build build-gui

# Report missing tools declared by this checkout.
[group('quality')]
doctor:
    @mise ls --local --missing --locked --no-header

# Format Rust, TOML, and Markdown.
[group('quality')]
fmt:
    RUST_LOG=warn taplo fmt
    cargo fmt --all
    rumdl fmt .

# Check formatting without changing files.
[group('quality')]
fmt-check:
    RUST_LOG=warn taplo fmt --check
    cargo fmt --all --check
    rumdl fmt --check .

# Run Clippy across the workspace.
[group('quality')]
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Apply machine-applicable Clippy repairs, then format.
[group('quality')]
fix *args:
    cargo clippy --fix --workspace --all-targets --allow-dirty "$@"
    just fmt

# Check package dependency direction.
[group('quality')]
check-architecture:
    cargo run --quiet -p xtask -- check-architecture

# Run all read-only quality gates.
[group('quality')]
check: fmt-check lint check-architecture
    ast-grep scan

# Run tests; forward Nextest selectors unchanged.
[group('quality')]
test *args:
    @cargo nextest run "$@"

# Exercise a prepared disposable VM selected by WINVM_RS_LIVE_HOME.
[group('quality')]
test-vm *args:
    @cargo nextest run --run-ignored only -p winvm-rs --test vm_smoke "$@"

# Collect coverage and remove instrumented build artifacts.
[group('quality')]
coverage *args:
    @cargo llvm-cov nextest "$@"
    @cargo clean --target-dir target/llvm-cov-target

# Run the release CLI, building when needed.
[group('run')]
run *args:
    cargo run --quiet --release -p winvm-rs -- "$@"

# Start the Windows VM.
[group('run')]
up:
    cargo run --quiet --release -p winvm-rs -- up

# Open the Windows desktop.
[group('run')]
vm:
    cargo run --quiet --release -p winvm-rs -- open

# Open the native console viewer for an already running VM.
[group('run')]
gui *args:
    cargo run --quiet --release -p winvm-gui -- "$@"

# Show the CLI command reference.
[group('run')]
help:
    cargo run --quiet --release -p winvm-rs -- --help
