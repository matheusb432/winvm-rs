set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]

mod winvm 'just/winvm.justfile'

_default:
    @just --list --unsorted

# Report missing Mise-managed tools without changing the host.
doctor:
    @mise ls --local --missing --locked --no-header

# Converge the development environment through Mise.
bootstrap *args:
    mise bootstrap --yes {{ args }}

# Fetch workspace dependencies and refresh generated local setup.
setup *args:
    cargo fetch {{ args }}
    mkdir -p .claude
    ln -sfn ../.agents/skills .claude/skills

# Spin up the Windows VM and open it in the browser to use like an end-user.
vm:
    just winvm vm

# Print the winvm-rs command reference.
help:
    just winvm help

# Build the release binary at target/release/winvm-rs[.exe].
build:
    just winvm build

# Format Rust and TOML in place.
fmt:
    just winvm fmt

# Check Rust and TOML formatting without writing.
fmt-check:
    just winvm fmt-check

# Run Clippy across every Rust workspace target with warnings denied.
lint:
    just winvm lint

# Run all read-only formatting, lint, ast-grep, and architecture checks.
check:
    just winvm check

# Run workspace tests, or use `just test coverage`; both preserve focused selectors.
test *args:
    just winvm test {{ args }}

# Run the release binary, building it first when missing.
run *args:
    just winvm run {{ args }}

# Install or refresh the binary on PATH (Linux; Windows via Git Bash).
install:
    just winvm install

# Remove the installed binary. Add --remove-config to also delete winvm-rs.toml/secrets.
uninstall *args:
    just winvm uninstall {{ args }}

# Rebuild and refresh the installed binary in place.
update:
    just winvm update

# Compatibility alias for full developer-environment convergence.
setup-all *args:
    just bootstrap {{ args }}
