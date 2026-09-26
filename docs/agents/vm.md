# VM state and guest control

## State transitions

Clone, import, switch, reset, and remove only while the VM is stopped.
Creating an empty state must not interrupt a running VM.

Preserve the complete Dockur storage and guest-control key when cloning; firmware and VM identity belong to the state alongside the disk.
Start clones with empty shared files and job history.
Keep replacement transactional so a failed reset preserves the previous state.

Container ownership labels and the runtime-home lock protect lifecycle and state mutations.
Preserve these checks, including rejection of storage mounted by another container.

## Guest execution

Standard commands run as the nonadministrator `winvm` account.
Elevation is explicit SYSTEM execution, with its own profile and environment.
Ordinary guest commands may start the selected VM and leave it running.

Do not replay requests after a helper restart.
Keep host request generation and guest request handling consistent when changing the protocol.

For live verification, use the disposable-home procedure in [Development](development.md#live-vm-verification).
