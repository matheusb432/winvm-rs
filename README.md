# winvm-rs

`winvm-rs` spins up a lean Windows 11 VM from Linux for testing desktop release builds. It wraps [dockur/windows](https://github.com/dockur/windows) through Docker and KVM, with Windows 11 LTSC as the default edition.

The CLI supports `create`, `up`, `down`, `status`, `test`, `send`, and `open`. Request-named cqrsy commands and queries own lifecycle decisions, release sequencing, and file-transfer policy. The dockur adapter implements one application-facing `VmClient` port for Docker, host storage, readiness, shared-directory discovery, and the guest protocol.

## Requirements

Development requires Mise and GitHub SSH access for the tagged cqrsy dependency. Mise installs the pinned Rust, Just, Taplo, ast-grep, and cargo-llvm-cov tools. Runtime VM commands also require Docker and `/dev/kvm`. Ubuntu 24.04 is the primary host. Windows 11 through Git Bash or MSYS2 is the secondary target.

Converge developer tools and generated integration links:

```sh
just bootstrap
```

## Build and verify

```sh
just build       # build target/release/winvm-rs[.exe]
just test        # run workspace tests through xtk-test
just fmt         # format Rust and TOML
just fmt-check   # check Rust and TOML formatting
just lint        # run Clippy with warnings denied
just check       # run formatting, Clippy, ast-grep, and architecture gates
just run --help  # run the release profile, building when needed
```

`just test <cargo-arguments>` preserves explicit Cargo package and manifest scopes, so `just test --package xtask` stays package-focused. Without an explicit package scope, the workspace remains the default. `just test coverage <cargo-llvm-cov-arguments>` applies the same scope rule and forwards coverage arguments in order.

Install or refresh the executable with `just install` or `just update`. Remove it with `just uninstall`. `WINVM_RS_BINDIR` overrides the default `~/.local/bin` destination.

## Configuration

Runtime configuration precedence is `WINVM_RS_*` environment variables, then the repository-root `winvm-rs.toml`, then defaults. Defaults are Windows 11 LTSC (`VERSION=11l`), 4 GiB RAM, 2 CPUs, a 64 GiB disk, and state under the repository-root `.winvm-rs/` directory.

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

Every numeric resource, port, and timeout must be non-zero. Relative runtime configuration paths resolve against the repository root embedded at compile time. State paths must identify entries below a filesystem root, cannot contain `..`, and cannot overlap one another. Supported environment overrides use the `WINVM_RS_` prefix; `WINVM_RS_CONFIG` selects a different TOML file.

`SHARED_VM_PATH` is a compile-time environment variable and must contain an absolute path. The repository `.cargo/config.toml` sets its portable default to this checkout's `shared-vm/` directory. Cargo builds that do not discover the repository config must export `SHARED_VM_PATH`; compilation fails with a configuration diagnostic when it is absent.

## VM lifecycle

```sh
winvm-rs create
winvm-rs up
winvm-rs status
winvm-rs test build/app.exe
winvm-rs send
winvm-rs send dist/app.exe
winvm-rs down
winvm-rs open
```

`send [--force] [paths]...` copies regular files and directories into the VM shared root without starting the VM. With no paths, it sends the contents of the directory compiled from `SHARED_VM_PATH`, independent of the invocation directory. Explicit paths remain caller-provided paths. The command uses the live container's `/shared` bind source when discoverable and otherwise uses the configured shared directory. Existing files refresh in place; replacing directories or changing a destination's type requires `--force`.

`test <artifact>` stops the VM, seeds or restores golden storage, starts the VM, waits for RDP readiness, stages the artifact under `/shared`, and observes the guest runner's exit code and output. Artifact names containing Windows batch metacharacters are rejected before any backend work.

`open` creates or starts the VM as needed and opens `http://localhost:<web_port>` in the host browser. `just vm` is its daily-driver shortcut.

## Workspace layout

- `src/` is the CLI process root: clap parsing, dispatch, presentation, browser launch, and exit codes.
- `crates/winvm-application/` owns cqrsy VM operations, typed requests and results, caller-relevant errors, lifecycle and transfer decisions, and `VmClient`.
- `crates/winvm-infra/` owns dockur configuration and the concrete `VmClient` implementation over Docker, filesystem, socket, and guest-runner effects.
- `tests/cli.rs` verifies the executable's help, output, filesystem behavior, diagnostics, and exit codes.
- `xtask/` owns bounded test execution, install effects, and the Cargo-metadata architecture gate.
- `mise.toml` and `mise.lock` own versioned developer-tool convergence; Just owns the stable command surface.
- `docs/adr/` records architectural decisions. ADR-0001 selects dockur/windows.
