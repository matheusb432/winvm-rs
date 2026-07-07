set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set working-directory := '..'

# Spin up the Windows VM (create or start) and open the web viewer to use it.
vm:
    bash scripts/run.sh open

# Print the winvm-rs command reference.
help:
    bash scripts/run.sh --help

# Build the release binary at target/release/winvm-rs[.exe].
build:
    cargo build --release

# Format Rust and TOML.
fmt:
    bash scripts/format.sh

# Check Rust and TOML formatting and enforce clippy (deny-on-warnings).
fmt-check:
    bash scripts/format.sh --check
    cargo clippy --workspace --all-targets -- -D warnings

# Run cargo tests + the install/script ShellSpec suite.
test *args:
    bash scripts/test.sh {{args}}

# Run the release binary, building it first when missing.
run *args:
    bash scripts/run.sh {{args}}

# Install or refresh the binary on PATH (Linux; Windows via Git Bash).
install:
    bash scripts/install.sh install

# Remove the installed binary. Add --remove-config to also delete winvm-rs.toml/secrets.
uninstall *args:
    bash scripts/install.sh uninstall {{args}}

# Rebuild and refresh the installed binary in place.
update:
    bash scripts/install.sh install
