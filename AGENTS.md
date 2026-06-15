# winvm-rs

`winvm-rs` is a standalone Rust CLI: a thin wrapper that spins up a lean Windows 11 VM from
Linux for testing release builds of desktop apps (e.g. wne). The backend VM provider is not
yet selected — `src/` is a clap skeleton, no lifecycle commands yet.

## Architecture

- Built on **clap-derive** (ADR-0002): the `Cli`/`Command` structs in `src/lib.rs` are the
  single source of truth for `--help`/`--version`/validation — no hand-curated help.
- `src/lib.rs` - `Cli` (clap `Parser`) + `Command` (clap `Subcommand`) +
  `run(cli) -> anyhow::Result<i32>`. `src/main.rs` parses argv and maps the result to a
  `process::exit` code.

## Exit Codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | unexpected/internal (any `Err` from `run`) |
| 2 | usage/bad args (emitted by clap) |

`run` returns `Ok(code)` for success codes; keep 0/1/2 stable as the tool grows.

## Maintenance

- Build: `just build` (release binary `target/release/winvm-rs[.exe]`).
- Test: `just test` = `cargo test` + the install ShellSpec suite (`spec/`). Run before committing.
  ShellSpec must be on PATH — install: `git clone --depth 1 https://github.com/shellspec/shellspec ~/.local/lib/shellspec && ln -sfn ~/.local/lib/shellspec/shellspec ~/.local/bin/shellspec`.
- Format TOML: `just fmt` / `just fmt-check` (taplo).
- Install the global shim: `just install`; refresh after a rebuild: `just update`; remove: `just uninstall`.
- Cross-platform: Ubuntu 24.04 (primary) + Windows 11 via Git Bash / MSYS2. **No PowerShell** — toolchain is bash + ShellSpec + cargo.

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

- **Linux compatibility is a hard requirement for all tooling/code** — Ubuntu 24.04 is the
  primary dev host; Windows 11 via Git Bash / MSYS2 is the secondary target. justfile recipes and
  `scripts/` are bash/POSIX; **no PowerShell**, no hardcoded `C:\`/`USERPROFILE` paths;
  `install.sh`, the ShellSpec suite, and cargo tests must not assume `.exe` names or a host OS —
  detect with `uname` (`cli_exe_suffix`), never silently fail. Fix Windows-only assumptions on sight.
- **Comments: brief, only when WHY is non-obvious.** Single-line Better-Comments markers
  (`// !` / `// ?` / `// *` / `// TODO:`). No doc blocks.
- **Never push agentically** - pushes are human-only. Commit locally.
- **Commit style (conventional).** `type(scope?): subject` - lowercase; no trailing period.
- **Respond in English.** Code follows Rust conventions.

## Claude Code skill bridge

`.claude/skills` is a generated, gitignored symlink to `.agents/skills` (Claude Code cannot scan
`.agents/` natively; Codex reads it directly). `just bootstrap` recreates it with a bash symlink
(`ln -sfn ../.agents/skills .claude/skills`) — no PowerShell. If the skills directory was just
created, restart Claude Code to pick it up. Portable skills always live in `.agents/skills/` —
never as a real `.claude/skills/` directory.
