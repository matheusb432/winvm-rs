set shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set windows-shell := ["bash", "-eu", "-o", "pipefail", "-c"]
set working-directory := '..'

# Install repo developer tools and refresh generated local setup.
all:
    bash scripts/setup.sh

# Install required repo developer tools.
tools:
    bash scripts/setup.sh --tools

# Install taplo for TOML formatting.
taplo:
    bash scripts/setup.sh --taplo

# Install ShellSpec for shell tests.
shellspec:
    bash scripts/setup.sh --shellspec

# Recreate .claude/skills -> .agents/skills so Claude Code sees cross-agent skills.
bootstrap:
    bash scripts/setup.sh --bootstrap

# Test the setup shell seam.
test:
    shellspec spec/setup_spec.sh
