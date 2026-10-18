# VM state and guest control

## State transitions

Reuse an existing state for ordinary work; clone only when the work explicitly requires absolute isolation.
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
Bind job metadata and results to their job ID and submitted execution identity.
Running records must report `running`; result records must report a terminal phase.
Malformed records fail inspection or waiting before a transfer can be published.

For live verification, use the disposable-home procedure in [Development](development.md#live-vm-verification).

## Desktop inspection and input

The native viewer connects to an already running VM through Dockur's `/websockify` endpoint on the configured browser port.
It displays the same QEMU console as the browser, including boot and Windows setup, without authenticating a Windows account or switching sessions.
Use shared VNC access so opening it does not disconnect other viewers.
Viewer input goes directly to QEMU, independently of the guest job protocol; coordinate it with browser users and guest automation.
Keep connection attempts bounded and release held input on focus loss or disconnect.
Release held input before closing a still-writable transport after a display-decoding failure; preserve the original failure for the viewer.
Viewer disconnects close the input channel so queued input can drain before releases; a full input queue follows the same bounded shutdown path.
Closing the viewer must leave VM power and disks unchanged.

`ui tree` lists top-level desktop windows as JSON.
`ui tree --window TITLE` returns the named window and its control-view descendants with `name`, `control_type`, `automation_id`, physical-pixel `bounds`, `depth`, `enabled`, and `offscreen`.
Titles and element names match exactly, including case; duplicate titles fail.
The output has `elements` and `truncated` fields, with at most 2048 elements and 32 descendant levels.
Empty bounds are `null`.

`ui invoke --window TITLE --name NAME` requires one visible, enabled element and tries Invoke, Toggle, SelectionItem, and ExpandCollapse patterns in that order.
If none is supported, it brings the window forward and clicks the element's center after checking that the center is not covered.
Duplicate matches or a truncated search fail without choosing an arbitrary element.
Pattern failures are reported; they do not trigger a second action through a click.

`click X Y` sends a left click at a physical pixel in the virtual desktop, including negative coordinates on secondary monitors.
`type TEXT` sends literal Unicode text to the foreground app; newlines and tabs become Enter and Tab.
`key COMBO` accepts distinct Ctrl/Alt/Shift/Win modifiers followed by a letter, digit, F1–F24, Enter, Tab, Escape/Esc, Space, Backspace, Delete, Insert, Home, End, PageUp, PageDown, or an arrow name.
Key names are case-insensitive.
Keep the desktop unlocked and coordinate input with other users of that session.

UI operations and screenshots reject SYSTEM execution in both the host and guest.
UI commands have a 30-second job deadline; the user agent serializes them and runs each in a disposable process so a blocked UI Automation provider can be terminated.
Guest-command input never reaches the UAC secure desktop, Windows setup, or an unavailable agent.
It cannot automate elevated apps through the standard-user session.
The native console viewer and browser send host QEMU input and are not constrained by those guest-agent restrictions.

These operations extend protocol 3 without changing its version.
Older helpers return `unknown operation`; refresh an existing state with `guest-setup` and run its printed installer before using the commands.
Setup restarts Windows.
Plain `ui tree` stdout is JSON; global `--json` retains the job envelope and places the tree JSON in `logs.stdout`.
Action commands return JSON describing the action through the same output convention.
