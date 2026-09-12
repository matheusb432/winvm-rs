set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set positional-arguments

_default:
    @just --list --unsorted

# Report missing tools declared by this checkout.
doctor:
    @mise ls --local --missing --locked --no-header

# Converge developer tools, then hydrate the checkout.
bootstrap *args:
    mise bootstrap --yes "$@"

# Fetch dependencies and refresh the generated Claude skill bridge.
setup *args:
    cargo fetch "$@"
    mkdir -p .claude
    ln -sfn ../.agents/skills .claude/skills

# Build the release CLI.
build:
    cargo build --release -p winvm-rs

# Run the release CLI, building when needed.
run *args:
    cargo run --quiet --release -p winvm-rs -- "$@"

# Start the Windows VM.
up:
    cargo run --quiet --release -p winvm-rs -- up

# Open the Windows desktop.
vm:
    cargo run --quiet --release -p winvm-rs -- open

# Show the CLI command reference.
help:
    cargo run --quiet --release -p winvm-rs -- --help

# Format Rust, TOML, and Markdown.
fmt:
    RUST_LOG=warn taplo fmt
    cargo fmt --all
    rumdl fmt README.md AGENTS.md

# Check formatting without changing files.
fmt-check:
    RUST_LOG=warn taplo fmt --check
    cargo fmt --all --check
    rumdl fmt --check README.md AGENTS.md

# Run Clippy across the workspace.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Apply machine-applicable Clippy repairs, then format.
fix *args:
    cargo clippy --fix --workspace --all-targets --allow-dirty "$@"
    just fmt

# Check package dependency direction.
check-architecture:
    cargo run --quiet -p xtask -- check-architecture

# Run all read-only quality gates.
check: fmt-check lint check-architecture
    ast-grep scan

# Run tests; forward Nextest selectors unchanged.
test *args:
    @cargo nextest run "$@"

# Exercise a prepared disposable VM selected by WINVM_RS_LIVE_HOME.
test-vm *args:
    @cargo nextest run --run-ignored only -p winvm-rs --test vm_smoke "$@"

# Collect coverage and remove instrumented build artifacts.
coverage *args:
    @cargo llvm-cov nextest "$@"
    @cargo clean --target-dir target/llvm-cov-target

# Verify the checkout and build release artifacts.
ship: check test build

# Install the CLI under WINVM_RS_INSTALL_ROOT or ~/.local.
install *args:
    cargo install --path crates/winvm-cli --root "${WINVM_RS_INSTALL_ROOT:-$HOME/.local}" --force "$@"

# Refresh the installed CLI.
update *args:
    just install "$@"

# Remove the Cargo-managed CLI installation.
uninstall *args:
    cargo uninstall --root "${WINVM_RS_INSTALL_ROOT:-$HOME/.local}" winvm-rs "$@"
