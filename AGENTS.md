# winvm-rs

winvm-rs is a Windows VM toolbox for a local Linux host using Dockur, Docker, and KVM. Preserve disk state by default. Fresh installation, cloning, switching, reset, and deletion are explicit state operations. Keep application-specific release workflows as composable guest commands or scripts.

## Architecture

- `crates/winvm-cli/src/cli.rs` owns clap definitions. `main.rs` resolves runtime configuration, dispatches operations, renders output, and maps guest or operational failures to exit code 1. Clap owns usage exit code 2.
- `crates/winvm-application/src/vm/` owns state-change and guest-command decisions, validated names and job IDs, requests, results, and ports. Use qualified cqrsy operation calls.
- `crates/winvm-infra/src/dockur/` owns local Docker effects, configuration, transactional state storage, and guest protocol files. Container ownership labels and the home lock protect lifecycle/state mutations.
- `crates/winvm-infra/guest/` is the guest helper and OEM installer. Windows' built-in .NET Framework compiler builds the helper. Keep C# 5 compatibility. Standard commands run as the nonadministrator `winvm`; elevation is explicit SYSTEM execution.
- `xtask/src/architecture.rs` checks actual Cargo package dependency direction. Application cannot depend on infrastructure or process roots; infrastructure cannot depend on process roots. Keep this gate small.

## Maintenance

- `just bootstrap` converges Mise tools and runs setup. `just setup` fetches Cargo dependencies and refreshes the Claude skill bridge.
- `just build` and `just run ...` use native Cargo release commands. `just install`, `just update`, and `just uninstall` use Cargo's installation model.
- `just fmt` formats Rust, TOML, and Markdown. `just check` runs formatting, Clippy, ast-grep, and the architecture gate.
- `just test` forwards arguments directly to Nextest. Use it before committing. Never run `cargo test`.
- `WINVM_RS_LIVE_HOME=/absolute/disposable/home just test-vm` explicitly exercises a prepared guest. Preserve unrelated VM disks and power states during manual verification.
- Keep Just recipes as native tool forwarders. xtask only owns repository-specific automation that needs Rust.

## Rules

- Invoke `technical-writing-voice` before writing any file and `coding-principles` before writing, reviewing, or refactoring code.
- Commit completed work atomically. Never push.
- Linux compatibility is required. Developer tooling must also work under Windows Git Bash/MSYS2. No PowerShell, hardcoded Windows host paths, or host `.exe` assumptions. Guest paths are Windows paths and must resolve from guest environment variables.
- Use runtime `--home`/`WINVM_RS_HOME` configuration; never embed the checkout path in an installed binary.
- Clone and switch only while stopped. Copy the complete Dockur storage and control key. Do not carry job history into clones, replay requests after a helper restart, or restore disks as a side effect of testing an app.
- Archive superseded implementations before pruning them. The original wrapper is retained by `archive/before-toolbox`; keep provenance out of active code.
- Respond in English. Assume this is a solo-dev project with authority for refactors and dependency choices.

## Claude skill bridge

`.claude/skills` is a generated, ignored symlink to `.agents/skills`. `just setup` recreates it. Portable repository skills belong in `.agents/skills`; global Rust skills come from the harness and must not be vendored.
