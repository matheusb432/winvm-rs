# Architecture

## Ownership

- The CLI owns clap definitions, runtime configuration resolution, operation dispatch, output rendering, and process exit status.
- The application layer owns state-change and guest-command decisions, validated names and job IDs, requests, results, and ports.
  Use qualified cqrsy operation calls at call sites.
- Infrastructure owns local Docker effects, configuration, transactional state storage, and the host side of the guest protocol.
- The guest helper and OEM installer own Windows-side setup and execution.
  The guest owns UI Automation, physical desktop coordinates, and SendInput; host commands submit these through the existing guest job boundary.
  Parse key combinations and bounded UI strings at the application boundary before starting a VM.

## Dependency direction

The application layer cannot depend on infrastructure or process roots.
Infrastructure cannot depend on process roots.
The CLI composes both layers.

`just check-architecture` checks actual Cargo package dependencies.
Keep the gate small and focused on dependency direction.

## CLI boundary

Map operational and guest failures to process exit code 1; clap owns usage errors and exit code 2.
Preserve native guest exit codes in job results.
See [VM state and guest control](vm.md) when a change crosses the host/guest boundary.
