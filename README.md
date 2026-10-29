# winvm-rs

A Windows VM toolbox for testing native CLI programs, daemons, installers, and desktop apps from a local Linux host. Windows runs through [dockur/windows](https://github.com/dockur/windows), Docker, and KVM. Windows 11 LTSC is the default.

Ordinary commands preserve the VM and leave it running. Installed tools and application data belong to a named disk state. Resetting that state is always explicit.

## Start here

Install Docker and enable access to `/dev/kvm` and `/dev/net/tun` on your Linux host. The CLI requires a local Docker Unix socket; remote contexts and Docker Desktop are outside its runtime scope. Development recipes take their tools from the machine's global toolset on `PATH`; Rust comes from rustup and `rust-toolchain.toml`.

```bash
just setup
just check
just test
just install

winvm-rs state create clean-win11
winvm-rs open
winvm-rs up
winvm-rs exec -- whoami.exe
```

The first `open` or `up` downloads and installs Windows. Use the viewer to watch installation. Set `readiness_timeout = 3600` in the configuration below for this first boot. A timeout leaves installation running; rerun `up` when ready.

Guest setup creates the standard `winvm` account and installs two small control helpers. It uses Windows' built-in .NET Framework compiler, then restarts Windows and signs in automatically. Rust, MSVC, SDKs, and application prerequisites remain explicit installations.

Use `just run ...` to run the CLI from this checkout without installing it.

## Disk states

Reuse an existing state for ordinary work: install, test, and remove the app in place. Clone only when the work explicitly requires absolute isolation, such as a clean-install check against an untouched image. Each clone copies a full Windows disk.

```bash
winvm-rs down
winvm-rs state clone clean-win11 app-test
winvm-rs state use app-test
winvm-rs up

winvm-rs down
winvm-rs state reset app-test --from clean-win11
winvm-rs state reset app-test --fresh
winvm-rs state use clean-win11
winvm-rs state remove app-test
winvm-rs state list
```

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

Each job has separate stdout, stderr, process identity, and exit status. Input is closed; interactive terminal programs are not supported. Default execution timeout is 300 seconds, including desktop launches; the maximum is seven days. Set a longer timeout for daemons and GUI sessions. Timeout and cancellation terminate the owned process tree. When the direct executable exits, remaining descendants are terminated too, so run the daemon or app executable directly instead of using `start` to detach it.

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

Guest control uses the existing Samba share. Elevated requests and cancellation require HMAC signatures; scripts are included in the signed request, and uploaded contents are checked against signed hashes before installation. The key is stored outside the share and restricted to administrators inside Windows. `guest-setup` temporarily stages this key for trusted initial installation and deletes that staged copy after success. Guest setup disables SMB metadata caching. The host configures Samba without leases, opportunistic locks, or links outside the share so host-written job files become visible promptly. This VM is a development environment, not a hostile-software sandbox.

## Native Windows VM installation

Prepare Rust and MSVC once through guest commands or a checked-in `.cmd` script, then clone that state. For example, after installing the prerequisites:

```bash
winvm-rs exec -- rustc.exe --version
winvm-rs exec -- cargo.exe --version
winvm-rs exec --timeout 1800 -- cargo.exe install just --locked
winvm-rs exec -- just.exe --version
winvm-rs down
winvm-rs state clone app-test rust-ready
```

For a release under test, replace the Cargo package and version with the actual release. Capture `--json` results when an agent needs to inspect stdout, stderr, and the native exit code. Run Cargo directly; winvm-rs waits on the actual process and owns its descendants, so lingering compiler helper processes cannot keep output pipes open indefinitely. CLI/daemon checks and desktop installer checks remain ordinary commands or scripts.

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

The old `create` and destructive `test` commands, implicit `send` directory, golden disk restoration, and `WINVM_RS_*` configuration overrides are retired. Use named states, explicit transfers, guest commands, and `config.toml`. `WINVM_RS_HOME` remains the runtime override; `WINVM_RS_INSTALL_ROOT` controls the host Cargo installation root. Previous source is archived at Git tag `archive/before-toolbox`.

## Development

`just fmt` formats Rust, TOML, and Markdown. `just check` runs formatting, Clippy, ast-grep, and the typed package dependency gate. `just test` and `just coverage` forward selectors directly to Nextest. `xtask` only owns the dependency gate; Cargo and the formatters own their native operations.

```bash
just test -p winvm-application
just coverage -p xtask
WINVM_RS_LIVE_HOME=/absolute/disposable/home just test-vm
```

The opt-in live test requires a prepared selected state with the current helper and leaves it running. It installs a small test executable into a unique user directory and checks real Windows arguments, identity, transfers, UTF-8 scripts, rejected request signatures, altered uploads, process cleanup, GUI launches, and screenshots. It also opens Notepad, clicks its editor, types and saves Unicode text, and invokes a menu by name. Set `WINVM_RS_LIVE_ARTIFACTS` to retain its screenshots. It never resets disks. Default `just test` runs without Docker or a VM.

Developer tooling supports Linux and Windows through Git Bash/MSYS2. VM management runs on local Linux. `just update` refreshes the Cargo-managed installation; `just uninstall` removes it. The retired `just winvm ...`, `just setup-all`, and `just test coverage` spellings are replaced by root recipes, `just setup`, and `just coverage`.

Exit codes remain **0** for success, **1** for operational or guest failure, and **2** for clap usage errors. `--json` emits machine-readable results on stdout and operational errors on stderr; clap usage diagnostics remain text. Foreground guest failures include the native exit code in the JSON result.
