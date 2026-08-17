# winvm-rs

`winvm-rs` is a standalone Rust CLI: a thin wrapper that spins up a lean Windows 11 VM from Linux for testing release builds of desktop apps (e.g. wne). The VM backend is **dockur/windows** (Docker + KVM, Win11 LTSC; ADR-0001). The process root exposes `create`/`up`/`down`/`status`/`test`/`send`/`open`, cqrsy application operations own those use cases, and the dockur infrastructure adapter supplies VM observations and effects through `VmClient`.

## Architecture

- `src/cli.rs` is the single clap-derive source for help, version, and validation. `src/main.rs` is the process root: it resolves concrete infrastructure, calls one application operation per command, renders output, and maps failures to exit code 1. `src/browser.rs` is the host-viewer adapter.
- `crates/winvm-application/src/vm/` owns request-named cqrsy commands and queries, typed requests/results/errors, VM lifecycle and release-test decisions, shared-folder transfer policy, and the application-facing `VmClient` port. It has no infrastructure or process-root dependencies.
- `crates/winvm-infra/src/dockur/` owns configuration resolution and the concrete `VmClient` adapter: Docker CLI protocol, host storage effects, readiness probes, shared-directory discovery, and the OEM guest protocol.
- `xtask/src/architecture.rs` enforces package dependency direction from locked Cargo metadata: application cannot depend on infrastructure or process roots, and infrastructure cannot depend on the process root.

## Exit Codes

| Code | Meaning |
| -- | -- |
| 0 | success |
| 1 | unexpected/internal (any `Err` from `run`) |
| 2 | usage/bad args (emitted by clap) |

`run` returns `Ok(())` for success. The process root maps application errors to 1, while clap emits 2 for invalid usage; keep 0/1/2 stable as the tool grows.

## Maintenance

- Setup: `just bootstrap` converges versioned developer tools through Mise, fetches workspace dependencies, and recreates the Claude skill bridge. `just setup-all` is its compatibility alias; `just setup` fetches dependencies and refreshes the generated link without invoking Mise.
- Build: `just build` invokes Cargo directly and writes `target/release/winvm-rs[.exe]`.
- Run: `just run --help` invokes the release profile through Cargo, which builds only when needed.
- Test: `just test` runs the Cargo workspace through `xtk_test`. Explicit Cargo package and target selectors stay focused. Run it before committing.
- Format: `just fmt` formats Rust and TOML; `just fmt-check` checks them. `just lint` runs Clippy. `just check` aggregates formatting, Clippy, the WinVM ast-grep rule, and workspace architecture gates.
- Install the global shim: `just install`; refresh after a rebuild: `just update`; remove: `just uninstall`.
- Just recipes are modular: root recipes are daily-driver forwarders; trivial `just winvm ...` commands invoke their native tools, while xtask owns bounded test execution, installation effects, and the architecture gate. Mise owns developer-tool convergence. Keep recipe bodies as thin forwarders.
- Cross-platform: Ubuntu 24.04 (primary) + Windows 11 via Git Bash / MSYS2. **No PowerShell** - tooling uses Bash, Mise, Just, and Cargo.

## Repo Skills

The Rust skills below are global (provided by the agent harness) - reference them by name; do NOT vendor them into `.agents/skills/`:

- General Rust skills: `rust-style`, `rust-error-handling`, `rust-type-design`, `rust-generics-traits`, `rust-concurrency`, `rust-performance`, `rust-crates`.
- Rust CLI building: `rust-cli-tooling`.

## Tool Graduation

If this CLI replaces copied scripts or another implementation, archive the old source before deleting it, keep any parity harness able to read the archived original, and update wrappers/docs before pruning the old deployed location. Keep source-line provenance out of active code; record it in plans, tags, fixtures, or harness metadata instead.

## Rules

- **Linux compatibility is a hard requirement for all tooling/code** - Ubuntu 24.04 is the primary dev host; Windows 11 via Git Bash / MSYS2 is the secondary target. Just recipes are bash/POSIX; **no PowerShell**, no hardcoded `C:\`/`USERPROFILE` paths; the xtask harness and Cargo tests must not assume `.exe` names or a host OS. Fix Windows-only assumptions on sight.
- **Respond in English.** Code follows Rust conventions.

## Claude Code skill bridge

`.claude/skills` is a generated, gitignored symlink to `.agents/skills` (Claude Code cannot scan `.agents/` natively; Codex reads it directly). `just setup` recreates it with `ln -sfn ../.agents/skills .claude/skills`, and `just bootstrap` runs that setup after Mise converges the tools. If the skills directory was just created, restart Claude Code to pick it up. Portable skills always live in `.agents/skills/` - never as a real `.claude/skills/` directory.
