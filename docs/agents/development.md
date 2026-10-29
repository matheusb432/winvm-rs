# Development

## Tool ownership

Keep Just recipes as native tool forwarders and xtask limited to repository-specific automation that needs Rust.

Development tools come from the machine's global toolset on `PATH`; Rust comes from rustup and `rust-toolchain.toml`.
`just setup` fetches Cargo dependencies and refreshes the generated Claude skill bridge.
Build and run recipes use native Cargo release commands; installation recipes use Cargo's installation model.
Use `just gui` to run the native console viewer, `just build-gui` to build it, and `just install-gui` to install it alongside the CLI.

`just fmt` formats Rust, TOML, and Markdown, including agent documentation.
`just check` runs formatting checks, Clippy, ast-grep, and the package dependency gate.
`just test` forwards arguments directly to Nextest and runs without Docker or a VM by default.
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

Refresh the selected state's helper with `guest-setup` when guest code changes, and verify the inbox compiler succeeds before relying on a live result.
The smoke journey opens a uniquely named Notepad document, locates its editor through UI Automation, clicks it, types Unicode text, saves with a key combination, and invokes a menu by name.
It checks the saved bytes and cancels its own Notepad job even when an assertion fails.
Keep desktop journeys sequential because raw input shares the foreground window.

For installer checks, inspect `ui tree` between pages and use exact accessible names with `ui invoke`.
Use bounds and `click` only when semantic controls are unavailable.
Check the Finish page and any launch checkbox against the actual launched application, retaining screenshots or tree output as evidence.
For a Finish page that starts another app, open the installer through the existing Explorer shell: a toolbox `launch` job terminates its descendants when the installer exits.
Close those shell-launched test apps explicitly after verification.
Keep application-specific installer scripts and artifacts outside the toolbox implementation.

## Repository skills and history

`.claude/skills` is a generated, ignored symlink to `.agents/skills`; `just setup` recreates it.
Portable repository skills belong in `.agents/skills`.
Global Rust skills come from the harness and must not be vendored.

The original wrapper is retained at Git tag `archive/before-toolbox`.
The implementation before the application workflow refactor is retained at `archive/before-vsa-refactor`.
