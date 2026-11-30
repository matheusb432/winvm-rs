# winvm-rs

Run Windows applications from a Linux terminal and collect their output, exit codes, logs, and screenshots. The Rust CLI manages a persistent Windows VM through [dockur/windows](https://github.com/dockur/windows), Docker, and KVM. A C# agent inside Windows runs commands, manages process trees, and drives desktop applications.

For example, with a prepared VM you can copy a build into Windows, run it as a standard user, and retrieve the results in a shell script.

```bash
winvm-rs send ./dist '%USERPROFILE%\app'
winvm-rs --json exec --cwd '%USERPROFILE%\app' -- '.\example.exe' report
winvm-rs get '%USERPROFILE%\app\results' ./results
```

[Quick start](#quick-start) · [Process management](#how-a-command-runs) · [Disk states](#disk-states) · [Desktop automation](#desktop-input-and-ui-automation) · [Configuration](#configuration-and-networking) · [Development](#development)

## Quick start

Use a Linux host with a local Docker Engine Unix socket and access to `/dev/kvm` and `/dev/net/tun`. Remote Docker contexts and Docker Desktop are unsupported. Install [Rust with rustup](https://rustup.rs/) and [just](https://github.com/casey/just#installation), then run these commands from the repository root.

```bash
just install --locked
export PATH="$HOME/.local/bin:$PATH"
winvm-rs --help
```

The default installation directory is `~/.local/bin`. Set `WINVM_RS_INSTALL_ROOT` to change the installation prefix, or use `just run ...` directly from the checkout.

The first boot downloads and installs Windows 11 LTSC by default. Allow extra time by setting `readiness_timeout = 3600` in [config.toml](#configuration-and-networking). Create a disk state and open the browser console to follow installation.

```bash
winvm-rs state create clean-win11
winvm-rs open
winvm-rs up
winvm-rs exec -- whoami.exe
```

Windows setup creates the standard `winvm` account, compiles the guest helpers with the built-in .NET Framework compiler, restarts Windows, and signs in automatically. If `up` times out, installation continues. Run `up` again to wait for the guest. Install any application prerequisites, such as Rust or MSVC, inside the VM separately.

Commands leave Windows running. Use `winvm-rs down` to stop it. The selected state retains installed tools and application data across restarts.

## How a command runs

1. **Submit.** The [Rust host](crates/winvm-application/src/guest/run_guest.rs) waits for the guest and submits a job through a [shared directory](crates/winvm-infra/src/dockur/guest/jobs.rs). The CLI can wait for the result or return a job ID immediately.
2. **Start.** The [C# agent](crates/winvm-infra/guest/Agent.cs#L425) uses P/Invoke to call the Windows process APIs. It sets up standard handles, creates the process suspended, and calls `AssignProcessToJobObject` before resuming its main thread. This puts the process under supervision before it can launch children.
3. **Clean up.** A Windows Job Object groups the process and its descendants. The agent sets `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` so closing the last handle to the job terminates remaining members. This also covers cancellation, timeout, and the case where the main executable exits while a helper process is still running.
4. **Collect.** The CLI reads the job result and separate output streams. The [live VM test](crates/winvm-cli/tests/vm_smoke.rs) uses a [C# test program](crates/winvm-cli/tests/fixtures/Probe.cs) to exercise guest execution and process cleanup on Windows.

For elevated desktop launches, the service starts a [worker in the interactive session](crates/winvm-infra/guest/Agent.cs#L499). The worker manages the application in its own job. This keeps desktop execution separate from the service session.

**Trust boundary.** Use this VM for development and testing with trusted software. Process supervision does not make the VM a sandbox for hostile code. See [configuration and networking](#configuration-and-networking) for guest permissions and control channels.

## Disk states

Reuse the selected state for everyday work. To test an installer while preserving a clean baseline, clone the state first. Each clone copies a full Windows disk.

```bash
winvm-rs down
winvm-rs state clone clean-win11 app-test
winvm-rs state use app-test
winvm-rs up
```

Run `winvm-rs down` before replacing or removing a state. **Reset and remove discard the target state's data.** Choose the operation that matches your next test.

| Goal | Command |
| --- | --- |
| List states | `winvm-rs state list` |
| Restore the test disk from the baseline | `winvm-rs state reset app-test --from clean-win11` |
| Prepare a new installation | `winvm-rs state reset app-test --fresh` |
| Switch back to the baseline | `winvm-rs state use clean-win11` |
| Delete the unused test disk | `winvm-rs state remove app-test` |

Each state has a directory containing the complete Dockur storage, its guest-control key, and its own shared files and job history. These are **bind-mounted host directories**, not Docker-managed volumes. Clones copy the disk, firmware variables, and VM identity together, but begin with empty job history and shared files. They use sparse copies and reflinks where the filesystem supports them.

Cloning, importing, switching, resetting, and removing require a stopped VM. Creating an empty state does not interrupt a running VM. The first state is selected automatically. Selecting another state removes the stopped container so its replacement can mount the chosen disk.

Reset prepares the replacement before moving the old state aside. A failed replacement restores the old directory. If the host crashes during the final rename, inspect the `.replaced-*` directory under `states/` before taking further action; it retains the previous state. Never clone a disk concurrently with an external Docker/QEMU process writing to it.

## Guest commands and processes

```bash
winvm-rs exec -- your-cli.exe --version
winvm-rs exec --cwd '%USERPROFILE%\app' --env RUST_LOG=debug -- '.\your-cli.exe' status
winvm-rs exec --timeout 1800 --elevated -- msiexec.exe /i 'Z:\installer.msi' /qn /norestart
winvm-rs script --timeout 1800 --elevated ./prepare-tools.cmd

job=$(winvm-rs exec --detach --timeout 86400 -- your-daemon.exe serve)
winvm-rs jobs show "$job"
winvm-rs jobs logs "$job"
winvm-rs jobs cancel "$job"
winvm-rs jobs wait "$job"
```

Guest commands start the selected VM automatically, wait for guest control, and leave Windows running. Executables receive literal arguments through the Windows process API. Use `cmd.exe /c` explicitly for shell expressions. `script` accepts UTF-8 `.cmd` and `.bat` files; its optional arguments cannot contain batch metacharacters. Guest paths and working directories accept Windows environment variables such as `%USERPROFILE%`; ordinary executable arguments remain literal.

The default account is a real nonadministrator. `--elevated` runs as **SYSTEM**, including a different profile and environment. Use it explicitly for machine-wide installers and service management. It does not simulate an administrator's personal profile.

Each job has separate stdout, stderr, process identity, and exit status. Input is closed; interactive terminal programs are not supported. Default execution timeout is 300 seconds, including desktop launches; the maximum is seven days. Set a longer timeout for daemons and GUI sessions. Run the daemon or app executable directly. Using `start` to detach it can cause [job cleanup](#how-a-command-runs) to terminate it when the launcher exits.

Logs remain available through `jobs` after completion and VM shutdown. `jobs logs --tail N` limits bytes per stream; `jobs wait --timeout N` bounds only that host-side wait. Stopping the host CLI does not implicitly cancel its guest job. The helper stops a running job when observed output exceeds 64 MiB; text rendering uses UTF-8, and the original stream files remain in the state's `shared/.winvm/jobs/` directory.

## Files and desktop apps

```bash
winvm-rs send ./dist '%USERPROFILE%\app'
winvm-rs send --force ./app.exe '%USERPROFILE%\app\app.exe'
winvm-rs get '%USERPROFILE%\app\logs' ./results/logs
winvm-rs launch --timeout 3600 -- '%USERPROFILE%\app\app.exe'
winvm-rs screenshot ./results/desktop.png
winvm-rs open
```

Transfer destinations are exact paths. Files and directories require `--force` when the destination exists; screenshots require a new output path. Transfer sources reject symlinks and Windows reparse points. Uploads support up to 10,000 entries and 32 directory levels; scripts and request metadata must fit within 1 MiB. Build on the guest's local disk after copying sources; use the share for transport.

`launch` returns a job ID and starts the application in the visible Windows desktop. `launch --elevated` uses SYSTEM in that same desktop session. Application log files can be retrieved with `get`. Screenshots capture the signed-in user's desktop; keep that desktop unlocked.

### Desktop input and UI Automation

```bash
winvm-rs launch -- notepad.exe
winvm-rs ui tree
winvm-rs ui tree --window 'Untitled - Notepad'
winvm-rs click 250 200
winvm-rs type 'Hello from winvm-rs — 日本語'
winvm-rs key Ctrl+S
winvm-rs ui invoke --window 'Save As' --name Cancel
```

Use the exact window titles and accessible names returned by `ui tree`; they depend on the application's language and version. Without `--window`, the tree lists desktop windows. With it, the tree includes that window's control-view descendants. JSON output contains `elements` and `truncated`; each element has `name`, `control_type`, `automation_id`, `bounds`, `depth`, `enabled`, and `offscreen`. Bounds are physical virtual-desktop pixels or `null`. Traversal stops at 2048 elements or 32 descendant levels and reports truncation.

`ui invoke` requires one visible, enabled element with the exact name. It invokes, toggles, selects, or expands the control through UI Automation, then falls back to a center click only when no supported pattern exists. Duplicate matches fail. A click fallback first brings the window forward and checks that the element's center is not covered.

`click X Y` sends a left click, accepting negative coordinates for secondary monitors. `type TEXT` sends up to 16384 UTF-8 bytes as literal Unicode, with newlines and tabs sent as Enter and Tab. `key COMBO` accepts case-insensitive Ctrl/Alt/Shift/Win modifiers followed by a letter, digit, F1–F24, Enter, Tab, Escape/Esc, Space, Backspace, Delete, Insert, Home, End, PageUp, PageDown, Left, Right, Up, or Down. For example: `key Ctrl+Shift+S`, `key Alt+F4`, or `key Enter`. Raw input targets the foreground app; keep other desktop interactions out of the same session while a sequence runs.

These commands run only as the signed-in standard user and have a 30-second deadline. They cannot operate on elevated apps, UAC's secure desktop, Windows setup, or an unavailable agent. UI jobs are serialized, and a stuck UI Automation provider is terminated with its worker process. Successful input submission does not prove the application processed it; inspect the next tree, screenshot, or application result.

When testing an installer's Finish-page launch checkbox, open setup through the existing Explorer shell. A toolbox `launch` job terminates its descendants when setup exits, which can also terminate the newly launched app. Shell-launched apps need explicit cleanup after verification.

The commands extend guest protocol 3. If an older helper reports `unknown operation`, run `guest-setup` and its printed installer to refresh the selected state; setup restarts Windows. Plain `ui tree` writes JSON directly to stdout. With global `--json`, the usual job result wraps that JSON string in `logs.stdout`. Action commands use the same output convention and report the action taken.

The browser viewer is useful for setup and observation. Dockur recommends RDP for regular desktop work. Connect to the configured RDP port and sign in as `winvm`; its generated password is available inside the guest's Winlogon configuration. The account is intentionally standard, so additional Windows policy may be needed to allow RDP sign-in. See [Dockur's desktop guidance](https://github.com/dockur/windows#how-do-i-connect-using-rdp).

### Native console viewer

`winvm-gui` is a minimal Iced viewer for the same QEMU console displayed in the browser.
It connects automatically, without a Windows username or password prompt, and shows boot, installation, and the current Windows desktop.
If Windows is locked, its lock screen appears inside the viewer.

```bash
winvm-rs up
just gui
# Optional installation:
just install-gui
winvm-gui --home /absolute/path/to/runtime-home
```

The viewer uses the same `--home` / `WINVM_RS_HOME` resolution as the CLI and connects to `bind` and `web_port` from `config.toml` through Dockur's existing `/websockify` endpoint.
An unspecified bind address becomes loopback.
It uses shared VNC access, so the browser and native viewer can remain connected to the same console.
Keep input coordinated between viewers.

The display scales to fit the window and follows resolution changes made by the guest.
Click the console to send keyboard and mouse input, including left, middle, and right buttons and scrolling.
Ctrl+Alt+G releases input; losing window focus also releases held keys and buttons.
Closing or disconnecting the viewer leaves VM power, disks, and the Windows console session unchanged.
The viewer does not start the VM; use Reconnect if the console is temporarily unavailable.

This version uses ZRLE, CopyRect, and raw framebuffer decoding.
Clipboard, audio, file transfer, IME composition, and changing the guest resolution from the window size are not included.
The guest UI Automation commands keep their existing standard-user restrictions; the native viewer sends input directly to QEMU's console, as the browser does.

## Configuration and networking

The runtime home is resolved from `--home`, then `WINVM_RS_HOME`, then `$XDG_DATA_HOME/winvm-rs`, or `$HOME/.local/share/winvm-rs`. It must be absolute. Nothing depends on the build checkout or current directory.

Create `config.toml` in that home to override defaults:

```toml
container = "winvm-rs"
version = "11l"
ram = "4G"
cpus = 2
disk = "64G"
bind = "127.0.0.1"
web_port = 8006
rdp_port = 3389
readiness_timeout = 300
publish = ["8080:8080"]
```

Control ports and service mappings bind to loopback by default. `publish` accepts `[IPv4:]host-port:guest-port[/tcp|udp]`; expose an address explicitly when another machine must connect. Windows Firewall and the application's listening address must also permit the connection. Apply changed container settings with `down` followed by `up`.

The default image is pinned by digest in [config.rs](crates/winvm-infra/src/dockur/config.rs). An explicit `image = "dockurr/windows@sha256:..."` overrides it. Verify an image upgrade on a clone before changing prepared states. The wrapper retains Dockur's KVM/TUN devices, `NET_ADMIN` capability, two-minute shutdown grace period, and QEMU disk defaults. It does not enable privileged Docker mode or add raw QEMU tuning.

Guest control uses the existing Samba share. Elevated requests and cancellation require HMAC signatures; scripts are included in the signed request, and uploaded contents are checked against signed hashes before installation. The key is stored outside the share and restricted to administrators inside Windows. `guest-setup` temporarily stages this key for trusted initial installation and deletes that staged copy after success. Guest setup disables SMB metadata caching. The host configures Samba without leases, opportunistic locks, or links outside the share so host-written job files become visible promptly.

## Preparing a Windows build environment

Install Rust and MSVC in the selected state through guest commands or a checked-in `.cmd` script. For example, if you prepared `clean-win11`, verify the toolchain and save a copy as `rust-ready`.

```bash
winvm-rs exec -- rustc.exe --version
winvm-rs exec -- cargo.exe --version
winvm-rs exec --timeout 1800 -- cargo.exe install just --locked
winvm-rs exec -- just.exe --version
winvm-rs down
winvm-rs state clone clean-win11 rust-ready
```

Run Cargo directly so the agent can track the build and clean up compiler helpers when it finishes.

## Migrating the earlier wrapper

The earlier wrapper's `.winvm-rs/storage` directory is preserved until you explicitly import or remove it. Its unlabelled container is never adopted or stopped implicitly. Use a different container name and control ports while keeping that installation available:

```bash
export WINVM_RS_HOME="$HOME/.local/share/winvm-toolbox"
mkdir -p "$WINVM_RS_HOME"
cat > "$WINVM_RS_HOME/config.toml" <<'TOML'
container = "winvm-toolbox"
web_port = 18006
rdp_port = 13389
readiness_timeout = 1800
TOML

docker stop --timeout 120 winvm-rs
winvm-rs state import existing "$PWD/.winvm-rs/storage"
winvm-rs guest-setup
winvm-rs open
```

Run the printed installer path from an elevated Command Prompt in the imported guest. Setup restarts Windows as the standard user. The original disk remains untouched. Re-run `guest-setup` and its installer when upgrading the embedded guest helper.

## Development

The [architecture guide](docs/agents/architecture.md) describes the Rust workspace and the boundary between the host and the Windows agent. Development recipes support Linux and Windows with Git Bash or MSYS2. VM management requires Linux.

The repository specifies its Rust toolchain in [rust-toolchain.toml](rust-toolchain.toml). For the full development workflow, put `taplo`, `rumdl`, `ast-grep`, and `cargo-nextest` on `PATH`. Coverage also uses `cargo-llvm-cov`.

```bash
just setup
just check
just test
```

`just fmt` formats Rust, TOML, and Markdown. `just check` runs formatting, Clippy, ast-grep, and the typed package dependency gate. `just test` and `just coverage` forward selectors directly to Nextest. `xtask` only owns the dependency gate; Cargo and the formatters own their native operations.

```bash
just test -p winvm-application
just coverage -p xtask
WINVM_RS_LIVE_HOME=/absolute/disposable/home just test-vm
```

The opt-in live test requires a prepared selected state with the current helper and leaves it running. It installs a small test executable into a unique user directory and checks real Windows arguments, identity, transfers, UTF-8 scripts, rejected request signatures, altered uploads, process cleanup, GUI launches, and screenshots. It also opens Notepad, clicks its editor, types and saves Unicode text, and invokes a menu by name. Set `WINVM_RS_LIVE_ARTIFACTS` to retain its screenshots. It never resets disks. Default `just test` runs without Docker or a VM.

Use `just update` to refresh the installed CLI and `just uninstall` to remove it.

CLI exit codes are **0** for success, **1** for operational or guest failure, and **2** for clap usage errors. `--json` emits machine-readable results on stdout and operational errors on stderr; clap usage diagnostics remain text. Foreground guest failures include the native exit code in the JSON result.

## License

winvm-rs is available under the [MIT License](LICENSE).
