# SLForge: current state and boundaries

The existing `MirrorServer` event bus is the canonical Rust bus. `Session::deal_damage`
dispatches a cancellable, mutable `BeforeDamage` on that bus. The standalone managed host
under `slforge/` is a prototype: **there is no connection between it and the server**, no
managed game API, and no gameplay events in C#. It is not yet an installable plugin framework.

For experiments with new SDK plugins the prototype uses an out-of-process .NET 8 host and
collectible per-plugin load contexts. A process boundary offers a potential crash boundary,
but synchronous hooks need measured deadlines, framing, reentrancy rules and an explicit
failure policy before integration. A managed callback can currently block its host indefinitely.
In-process hostfxr could reduce IPC latency while sharing crash and stall risks; neither option
has been benchmarked here. A collectible context is a request to unload, not proof that a
plugin's threads or references have been collected.

The inspected AnacondaFullRP project targets .NET Framework 4.8.1 and references LabAPI,
EXILED, Harmony and Unity/game assemblies. .NET 8 does not establish compatibility with that
environment. Mono and in-process hosting remain untested for these projects; no final runtime
choice for original plugins is made. No project or DLL is classified compatible without
the requested build and behavior checks. Harmony on managed IL does not patch Rust functions.

The independent host reads JSON lines from standard input and returns JSON lines on standard
output. This is an experimental control interface, not the versioned bridge contract. Its
plugins are trusted code; it does not provide a security sandbox, dependency graph validation,
timeouts, durable object handles, server state access, or automatic cleanup of plugin threads.
