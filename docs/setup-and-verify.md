# Setup and verify winvm-rs

## Build

- `just build` writes `target/release/winvm-rs[.exe]`.
- `just run --help` invokes the release profile through Cargo, which builds only when needed.
- The pinned Rust toolchain is declared in `rust-toolchain.toml`.
- The application crate resolves cqrsy from its `v0.10.0` Git tag through GitHub SSH. The xtask resolves xtk-test from its `v0.9.0` Git tag through the same transport.

## Setup

- `just setup-all` installs taplo and ShellSpec and refreshes `.claude/skills`.
- `just setup taplo` installs only taplo.
- `just setup shellspec` installs only ShellSpec.
- `just bootstrap` refreshes the generated skill bridge.

## Install

- On Ubuntu 24.04, run `./install-winvm-rs.sh` or `just install`.
- On Windows 11 through Git Bash or MSYS2, run `just install`.
- `WINVM_RS_BINDIR` overrides the default `~/.local/bin` destination.
- `just update` rebuilds and refreshes an installed executable.
- `just uninstall` removes the executable. Add `--remove-config` to request config deletion and `--force` to skip confirmation.

## Verification

- `winvm-rs --version` exits 0.
- `winvm-rs bogus` exits 2 through clap validation.
- `WINVM_RS_KVM_PATH=/definitely/not/dev/kvm winvm-rs create` exits 1 with a KVM diagnostic.
- `PATH= winvm-rs status` exits 1 with a Docker-not-found diagnostic.
- `winvm-rs send` copies the compile-time `SHARED_VM_PATH` contents without requiring Docker.
- `winvm-rs send <path>` copies explicit files or directories and reports guest paths.
- `just test` runs workspace and setup ShellSpec suites through xtk-test, with bounded processes and logs under `.artifacts/`.
- `just test <cargo-arguments>` selects only Cargo and preserves its native package, target, and test scope. `just setup test` runs only the ShellSpec seam.
- `just fmt-check` checks TOML, Rust, and Markdown formatting.
- `just lint` runs Clippy across every workspace target with warnings denied.
- `just check` aggregates formatting, Clippy, ast-grep, and application/infrastructure/process-root dependency direction from locked Cargo metadata.

The process root calls request-named cqrsy commands and queries directly. These operations own VM state decisions and depend on the application `VmClient` port. The dockur crate implements that port with external observations and effects.

## Runtime behavior

`create` maps validated configuration to dockur's `VERSION`, `RAM_SIZE`, `CPU_CORES`, `DISK_SIZE`, ports, devices, and bind mounts. Configuration precedence is `WINVM_RS_*`, the repository-root `winvm-rs.toml`, then defaults. Numeric values must be non-zero. Relative configuration paths resolve against the repository root embedded at compile time. State paths cannot target a filesystem root, contain parent-directory components, or overlap one another.

`test <artifact>` requires an existing VM. It stops the container, seeds or restores golden storage, starts the VM, waits for RDP readiness, stages the artifact under `/shared`, and waits for the OEM guest runner to write `exit-code.txt`.

`send [--force] [paths]...` is passive. With no paths, it reads the absolute directory compiled from `SHARED_VM_PATH`; `.cargo/config.toml` defaults that variable to the repository `shared-vm/` directory. It discovers the existing container's `/shared` source when possible and otherwise uses the configured shared directory. Existing files refresh in place; replacing directories or changing destination type requires `--force`.

`open` creates or starts the VM as needed and opens the dockur web viewer through the host platform launcher.

## Tooling layout

- Root Just recipes are daily-driver forwarders.
- `just/winvm.justfile` invokes native tools directly for trivial commands and delegates aggregate or effectful automation to `xtask`.
- `just/setup.justfile` owns the portable setup shell seam.
- `xtask` owns aggregate static verification, bounded test execution, installation effects, and architecture policy.
