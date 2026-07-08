# winvm-rs

Spin up a lean Windows 11 VM from Linux to test release builds of desktop apps.

## Status: dockur provider automation

Backend selected — **dockur/windows** (Docker + KVM), Win11 LTSC by default (ADR-0001). The clap surface exposes the VM lifecycle — `create` / `up` / `down` / `status` / `test` / `send` / `open` — over a backend-agnostic `Provider` seam. The dockur adapter drives the Docker CLI, mounts `/storage`, `/shared`, and `/oem`, maps `docker inspect` plus an RDP readiness probe to `VmStatus`, stages `test <artifact>` through the dockur shared folder with a guest-side runner installed from `/oem/install.bat`, and passively copies `send <paths>...` into the shared root.

Runtime use needs Docker + `/dev/kvm` on the host. The first `create` is still the slow Windows install; later `test` runs reset `/storage` from a host-side golden copy before starting the VM.

## Requirements

`just`, the Rust toolchain (`cargo`), ShellSpec (for the setup-script suite), and taplo (for TOML formatting). Runtime VM commands also need Docker and KVM (`/dev/kvm`). Linux-first; the binary lands in `~/.local/bin`. No PowerShell.

Repo setup (user-local tools + generated skill bridge):

```sh
just setup-all      # taplo + ShellSpec + .claude/skills symlink
just setup taplo    # taplo only
```

## Build & Install

```sh
just build        # xtask builds target/release/winvm-rs[.exe]
just run --help    # build if missing, then run target/release/winvm-rs[.exe]
just install      # idempotent: build + place on PATH (Linux; Windows via Git Bash)
just uninstall    # remove the binary (--remove-config also deletes config; confirms)
just test         # cargo test + setup ShellSpec suite
just fmt-check     # taplo fmt --check + pinned-nightly cargo fmt --check (.rustfmt-nightly)
```

On Ubuntu, `./install-winvm-rs.sh` additionally ensures `~/.local/bin` is on your `PATH`. Override the install directory with `WINVM_RS_BINDIR`.

## Configuration

`VmConfig::resolve()` layers `WINVM_RS_*` environment variables over `winvm-rs.toml` over lean defaults. Defaults are Win11 LTSC (`VERSION=11l`), 4 GiB RAM, 2 CPUs, 64 GiB disk, and state under `.winvm-rs/`.

Example `winvm-rs.toml`:

```toml
version = "11l"
ram = "4G"
cpus = 2
disk = "64G"
name = "winvm-rs"
storage_dir = ".winvm-rs/storage"
shared_dir = ".winvm-rs/shared"
oem_dir = ".winvm-rs/oem"
golden_dir = ".winvm-rs/golden"
web_port = 8006
rdp_port = 3389
readiness_timeout_secs = 300
test_timeout_secs = 3600
```

Supported overrides include `WINVM_RS_CONFIG`, `WINVM_RS_VERSION`, `WINVM_RS_RAM`, `WINVM_RS_CPUS`, `WINVM_RS_DISK`, `WINVM_RS_NAME`, `WINVM_RS_STORAGE_DIR`, `WINVM_RS_SHARED_DIR`, `WINVM_RS_OEM_DIR`, `WINVM_RS_GOLDEN_DIR`, `WINVM_RS_KVM_PATH`, `WINVM_RS_WEB_PORT`, `WINVM_RS_RDP_PORT`, `WINVM_RS_READINESS_TIMEOUT_SECS`, and `WINVM_RS_TEST_TIMEOUT_SECS`.

## VM lifecycle

```sh
winvm-rs create              # docker run dockurr/windows and perform first Windows install
winvm-rs up                  # docker start
winvm-rs status              # not created | provisioning | stopped | running | unknown
winvm-rs test build/app.exe  # reset storage from golden, stage artifact, run in guest
winvm-rs send                # copy shared-vm/* into Desktop\Shared
winvm-rs send dist/app.exe   # copy explicit paths into Desktop\Shared
winvm-rs down                # docker stop
winvm-rs open                # create-or-start the VM, then open the web viewer to use it
```

`send [--force] [paths]...` copies regular files and directories recursively into the shared root. With no paths, it sends the contents of the gitignored `shared-vm/` folder, so the daily workflow is drop files there and run `winvm-rs send`. If the VM container exists, it uses Docker's actual `/shared` bind source, so the command still works when run from a different directory than `create`. If no container/mount is discoverable, it falls back to configured `shared_dir` (`.winvm-rs/shared` by default) for offline staging. It never starts the VM, resets golden storage, or writes guest runner files. Existing regular files are refreshed in place; replacing directories or changing a destination's file/directory type requires `--force`.

`open` is the one-command, end-user bring-up: it brings the VM up (creating or starting as needed, leaving a running one alone) and opens dockur's web viewer (`http://localhost:<web_port>`) in the host browser. `just vm` is the daily-driver shortcut for it.

`create` writes the guest runner into `/oem`. After the first successful Windows install, keep the VM stopped and run `winvm-rs test <artifact>` once to seed `.winvm-rs/golden` from `/storage`; later test runs copy that golden storage back before booting.

## Layout

- `src/` - `lib.rs` (`Cli`/`Command` clap structs + `run()` dispatch), `provider.rs` (the backend-agnostic `Provider` seam: trait + `VmStatus` / `ProviderError` / `VmConfig` / `WinVersion`), `provider/dockur.rs` (the Docker CLI dockur adapter), `main.rs` (thin entrypoint). `tests/cli.rs` (assert_cmd behavior tests).
- `docs/adr/` - architecture decision records (ADR-0001: VM backend = dockur/windows).
- `justfile`, `just/` - modular just recipes. Root recipes are daily-driver forwarders; `just winvm ...` delegates CLI lifecycle/build/test/format/run/install to the embedded `xtask` crate, and `just setup ...` owns developer setup.
- `xtask/` - embedded Rust automation harness invoked as `cargo run -p xtask -- <verb>`; it is never installed.
- `scripts/` - the remaining bash/POSIX setup seam (`setup.sh`) with shared helpers in `common.sh`. `install-winvm-rs.sh` is the Ubuntu PATH bootstrap.
- `spec/` - ShellSpec suite (`.shellspec`, `spec_helper.sh`, setup script spec). `taplo.toml`, `.agents/skills/` (repo-local skills only — global Rust skills are referenced in AGENTS.md, not vendored), `docs/`.
