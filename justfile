set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]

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

# Format Rust and TOML.
fmt:
    just winvm fmt

# Check Rust and TOML formatting without writing.
fmt-check:
    just winvm fmt-check

# Run cargo tests + the install/script ShellSpec suite.
test *args:
    just winvm test {{args}}

# Run the release binary, building it first when missing.
run *args:
    just winvm run {{args}}

# Install or refresh the binary on PATH (Linux; Windows via Git Bash).
install:
    just winvm install

# Remove the installed binary. Add --remove-config to also delete winvm-rs.toml/secrets.
uninstall *args:
    just winvm uninstall {{args}}

# Rebuild and refresh the installed binary in place.
update:
    just winvm update

# Install repo developer tools and refresh generated local setup.
setup-all:
    just setup all

# Recreate .claude/skills -> .agents/skills so Claude Code sees cross-agent skills.
bootstrap:
    just setup bootstrap
