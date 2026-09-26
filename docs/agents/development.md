# Development

## Tool ownership

Keep Just recipes as native tool forwarders and xtask limited to repository-specific automation that needs Rust.

`just bootstrap` converges Mise tools and runs setup.
`just setup` fetches Cargo dependencies and refreshes the generated Claude skill bridge.
Build and run recipes use native Cargo release commands; installation recipes use Cargo's installation model.

`just fmt` formats Rust, TOML, and Markdown, including agent documentation.
`just check` runs formatting checks, Clippy, ast-grep, and the package dependency gate.
`just test` forwards arguments directly to Nextest and runs without Docker or a VM by default.

## Live VM verification

When a change needs real guest verification, select a prepared state in a disposable runtime home explicitly:

```bash
WINVM_RS_LIVE_HOME=/absolute/disposable/home just test-vm
```

This test leaves the selected VM running.
Preserve unrelated VM disks and power states during manual verification, and report live guest coverage separately from host checks.

## Repository skills and history

`.claude/skills` is a generated, ignored symlink to `.agents/skills`; `just setup` recreates it.
Portable repository skills belong in `.agents/skills`.
Global Rust skills come from the harness and must not be vendored.

The original wrapper is retained at Git tag `archive/before-toolbox`.
