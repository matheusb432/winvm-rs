# winvm-rs — setup and verify

## Build

- `just build` → `target/release/winvm-rs[.exe]`.
- Toolchain: stable (see `rust-toolchain.toml`). HTTP client is `ureq` (rustls-backed) — no system OpenSSL needed on Ubuntu.

## Setup

- `just setup-all` installs repo developer tools (taplo + ShellSpec) and refreshes `.claude/skills -> .agents/skills`.
- `just setup taplo` installs taplo only (`cargo install taplo-cli --locked`).
- `just setup shellspec` installs ShellSpec only.

## Install

- Ubuntu 24.04 (primary): `./install-winvm-rs.sh`, or `just install`.
- Windows 11 (via Git Bash / MSYS2): `just install`.
- Idempotent: re-running install with an unchanged binary is a no-op.
- Override the target dir with `WINVM_RS_BINDIR` (default `~/.local/bin`).
- Uninstall: `just uninstall` (add `--remove-config` to also delete winvm-rs.toml/secrets — confirms; `--force` to skip the prompt).

## Verify

- `winvm-rs --version` → `winvm-rs 0.1.0`, exit 0.
- `winvm-rs bogus` → unknown-command message, exit 2.
- `WINVM_RS_KVM_PATH=/definitely/not/dev/kvm winvm-rs create` → clear KVM error, exit 1.
- `PATH= winvm-rs status` → clear Docker-not-found error, exit 1.
- `winvm-rs send` → copies the contents of gitignored `shared-vm/`; `winvm-rs send <path>` copies explicit files/directories into the existing container's `/shared` bind source when discoverable, falls back to `shared_dir` for offline staging, prints Desktop `Shared` guest paths, and returns exit 1 for missing sources, an absent/empty default folder, or directory/type destination collisions without `--force`.
- `just test` → cargo tests + setup ShellSpec suite green.
- `just fmt-check` → taplo TOML check + pinned-nightly `cargo +"$(cat .rustfmt-nightly)" fmt --check`.

## Runtime VM Use

- Host requirements: Docker on `PATH`, a working Docker daemon, and `/dev/kvm`.
- `winvm-rs create` runs `dockurr/windows` with `VERSION`, `RAM_SIZE`, `CPU_CORES`, and `DISK_SIZE` mapped from `VmConfig`.
- Config precedence: `WINVM_RS_*` environment variables → `winvm-rs.toml` → lean defaults.
- State defaults to `.winvm-rs/`: `/storage`, `/shared`, `/oem`, and the golden storage copy.
- `winvm-rs test <artifact>` requires an existing VM. It stops the container, seeds or restores the golden storage copy, starts the VM, waits for RDP readiness, stages the artifact under `/shared`, and waits for the guest runner to write `exit-code.txt`.
- `winvm-rs send [--force] [paths]...` is passive: with no paths it copies the contents of gitignored `shared-vm/`; with paths it copies those explicit files/directories. It targets Docker's existing `/shared` bind source when the VM container is present, otherwise the configured shared root for offline staging. It does not start the VM, reset golden storage, or write guest runner files. Existing regular files are refreshed in place; replacing directories or changing a destination's file/directory type requires `--force`. In Windows, the files appear under Desktop `Shared` / `\\host.lan\Data`.
- `winvm-rs open` (or `just vm`) is the one-command end-user bring-up: it creates or starts the VM as needed (leaving a running one alone) and opens dockur's web viewer (`http://localhost:<web_port>`) in the host browser via `xdg-open` (Linux) / `start` (Git Bash).

## Tooling Layout

- Root `justfile` is a daily-driver forwarder. Domain recipes live under `just/`.
- `just winvm ...` owns CLI build/test/format/run/install recipes through the embedded `xtask` harness.
- `just setup ...` owns repo developer setup recipes.
- `xtask/` carries build/test/format/run/install orchestration. `scripts/setup.sh` remains the setup/bootstrap seam and is covered by `spec/setup_spec.sh`.
