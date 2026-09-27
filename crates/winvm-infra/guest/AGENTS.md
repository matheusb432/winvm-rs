# Windows guest helper

Keep the helper compatible with C# 5 and Windows' built-in .NET Framework compiler.
The OEM installer must build it without requiring a separately installed SDK.

UI Automation uses the Framework's WPF assemblies, including WindowsBase for rectangle and point types.
Keep their compiler references resolved from `%WINDIR%`.
Use MTA worker processes for UI Automation and let the existing process job enforce timeout and cancellation.
Reject desktop operations for elevated requests and noninteractive or administrator identities before touching UI or input.
Keep SendInput's native union layout valid on both 32-bit and 64-bit processes, and release injected keys on partial insertion failures.
See the [desktop contract](../../../docs/agents/vm.md#desktop-inspection-and-input) for protocol and selection behavior.
