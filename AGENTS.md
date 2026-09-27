# winvm-rs

winvm-rs is a Windows VM toolbox for a local Linux host using Dockur, Docker, and KVM.
Keep application-specific release workflows as composable guest commands or scripts.

## Repository rules

- Invoke `technical-writing-voice` before writing any file and `coding-principles` before writing, reviewing, or refactoring code.
- Respond in English.
  Assume a solo-dev project with authority for refactors and dependency choices.
- Preserve VM disks and unrelated power states.
  Fresh installation, cloning, switching, reset, and deletion are explicit state operations; never restore disks as a side effect of testing an app.
- Linux compatibility is required.
  Developer tooling must also work under Windows Git Bash/MSYS2.
  Do not use PowerShell, hardcoded Windows host paths, or host `.exe` assumptions.
  Resolve guest Windows paths from guest environment variables.
- Resolve the runtime home through `--home`/`WINVM_RS_HOME`; never embed the checkout path in an installed binary.
- Keep desktop inspection and input in the signed-in standard-user session.
  Read the [guest UI contract](docs/agents/vm.md#desktop-inspection-and-input) before changing UI Automation, input, or installer verification.
- Use `just --list` to discover development commands.
  Run `just check` and `just test` before committing; `just test` uses Nextest.
  Never run `cargo test`.
- Archive superseded implementations before pruning them.
  Keep provenance out of active code.
- When changing a documented contract, update its guidance in the same change.
  Describe stable responsibilities and contracts rather than source-file inventories.
- Commit completed work atomically.
  Never push.

## Task guidance

Read the matching guide before changing that area.

| Work | Read when relevant |
| -- | -- |
| Architecture, ownership, CLI boundaries, or dependency direction | [Architecture](docs/agents/architecture.md) |
| VM lifecycle, disk states, guest commands, or desktop automation | [VM state and guest control](docs/agents/vm.md) |
| Developer tooling, verification, or repository skills | [Development](docs/agents/development.md) |
