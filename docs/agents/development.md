# Development

## Set up a checkout

Install [rustup](https://rustup.rs/), [Just](https://just.systems/), [Taplo](https://taplo.tamasfe.dev/), [rumdl](https://github.com/rvben/rumdl), [ast-grep](https://ast-grep.github.io/), and [cargo-nextest](https://nexte.st/) on your `PATH`.
Rustup reads [rust-toolchain.toml](../../rust-toolchain.toml) to select Rust, Clippy, and rustfmt.
The default checks and tests run on the host without Docker or a Windows VM.

```bash
just setup
just check
just test
```

`just setup` fetches Cargo dependencies and links the [repository skills](../../.agents/skills/README.md) for Claude Code.
`just check` runs formatting checks, Clippy, ast-grep, and the [package dependency check](architecture.md#dependency-direction).
`just test` forwards arguments to Nextest.
Use `just fmt` to format Rust, TOML, and Markdown.

Keep Just recipes as wrappers around the underlying tools and reserve xtask for repository-specific automation that needs Rust.
Build and run recipes use Cargo's release profile.
Installation recipes use Cargo's installation model.

## Console viewer

Use `just gui` to run the native console viewer, `just build-gui` to build it, and `just install-gui` to install it alongside the CLI.

The GUI protocol tests use a local WebSocket/RFB server to check shared access without authentication, compressed pixels, resolution changes, input release, malformed rectangles, and disconnects.
For native window inspection without Windows, run `cargo run -p winvm-gui --example console_fixture`, then run the viewer command it prints.
The fixture displays four colored quadrants and logs received input; F9 changes resolution and F10 sends an invalid rectangle.
It exits after five minutes.

## Live VM verification

When a change needs real guest verification, select a prepared state in a disposable runtime home explicitly:

```bash
WINVM_RS_LIVE_HOME=/absolute/disposable/home just test-vm
```

This test leaves the selected VM running.
Preserve unrelated VM disks and power states during manual verification, and report live guest coverage separately from host checks.

Refresh the selected state's helper with `guest-setup` when guest code changes, and verify that the C# compiler included with Windows builds the helper successfully.
The desktop test opens a uniquely named Notepad document, locates its editor through UI Automation, clicks it, types Unicode text, saves with a key combination, and invokes a menu by name.
It checks the saved bytes and cancels its own Notepad job even when an assertion fails.
Run desktop tests sequentially because raw input shares the foreground window.

For installer checks, inspect `ui tree` between pages and use exact accessible names with `ui invoke`.
Use bounds and `click` only when semantic controls are unavailable.
Check the Finish page and any launch checkbox against the actual launched application, retaining screenshots or tree output as evidence.
For a Finish page that starts another app, open the installer through the existing Explorer shell: a toolbox `launch` job terminates its descendants when the installer exits.
Close those shell-launched test apps explicitly after verification.
Keep application-specific installer scripts and artifacts outside the toolbox implementation.
