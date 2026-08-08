set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]

mod md 'just/md.justfile'
mod setup 'just/setup.justfile'
mod winvm 'just/winvm.justfile'

_default:
    @just --list --unsorted

# Spin up the Windows VM and open it in the browser to use like an end-user.
vm:
    just winvm vm

# Print the winvm-rs command reference.
help:
    just winvm help

# Build the release binary at target/release/winvm-rs[.exe].
build:
    just winvm build

# Format Rust, TOML, and Markdown in-place.
fmt:
    just winvm fmt
    just md fmt

# Check Rust, TOML, and Markdown formatting without writing.
fmt-check:
    just winvm fmt-check
    just md fmt-check

# Run Clippy across every Rust workspace target with warnings denied.
lint:
    just winvm lint

# Run all read-only formatting, lint, ast-grep, and architecture checks.
check:
    just winvm check

# Run tests, or use `just test coverage`; coverage defaults to quiet and forwards cargo-llvm-cov arguments.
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

# Install repo developer tools and refresh generated local setup.
setup-all:
    just setup all

# Recreate .claude/skills -> .agents/skills so Claude Code sees cross-agent skills.
bootstrap:
    just setup bootstrap
