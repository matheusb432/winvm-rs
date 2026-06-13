# winvm-rs

`winvm-rs` is a standalone Rust CLI. (Describe what it does here.)

## Architecture

- `src/lib.rs` - `run(args) -> ExitCode` + the `ExitCode` enum (machine-readable exit-code
  contract). `src/main.rs` is a thin `process::exit` shim.

## Exit Codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | unexpected/internal |
| 2 | usage/bad args |

Extend with command-specific codes as the tool grows; keep 0/1/2 stable.

## Maintenance

- Build: `just build` (release binary `target/release/winvm-rs[.exe]`).
- Test: `just test` = `cargo test` + the install Pester suite. Run before committing.
- Format TOML: `just fmt` / `just fmt-check` (taplo).
- Install the global shim: `just install`; refresh after a rebuild: `just update`; remove: `just uninstall`.
- Cross-platform: Windows 11 + Ubuntu 24.04 (pwsh 7).

## Repo Skills

The Rust skills below are global (provided by the agent harness) — reference them by name;
do NOT vendor them into `.agents/skills/`:

- General Rust skills: `rust-style`, `rust-error-handling`, `rust-type-design`,
  `rust-generics-traits`, `rust-concurrency`, `rust-performance`, `rust-crates`.
- Rust CLI building: `rust-cli-tooling`.

## Tool Graduation

If this CLI replaces copied scripts or another implementation, archive the old source before
deleting it, keep any parity harness able to read the archived original, and update wrappers/docs
before pruning the old deployed location. Keep source-line provenance out of active code; record it
in plans, tags, fixtures, or harness metadata instead.

## Rules

- **Comments: brief, only when WHY is non-obvious.** Single-line Better-Comments markers
  (`// !` / `// ?` / `// *` / `// TODO:`). No doc blocks.
- **Never push agentically** - pushes are human-only. Commit locally.
- **Commit style (conventional).** `type(scope?): subject` - lowercase; no trailing period.
- **Respond in English.** Code follows Rust conventions.
