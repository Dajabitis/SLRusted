# In-process interop prototype

This document started as a standalone prototype. The in-process host is now integrated into the
server runtime (`slforge-inprocess` + `slrusted/src/slforge.rs`), but this file remains useful as
fixture/benchmark history. Do not interpret fixture success as proof that the full SLForge gameplay
API, all real events, or production compatibility requirements are complete.

The prototype dynamically loads an explicitly supplied official `nethost` library, obtains
the hostfxr path and starts the CLR using the hosting API. The hostfxr and nethost handles
remain loaded for the lifetime of the process. It resolves managed `UnmanagedCallersOnly`
entry points once, checks a prototype ABI version and passes fixed-layout values and C ABI
function pointers directly.
The managed callback borrows a native stack result only for the duration of the call. The
native callback touches a separate atomic counter; it does not borrow the game world. Neither
side transfers ownership of the buffers. Managed exceptions and unwinding panics in the
native callback are contained; process-aborting panics cannot be recovered. The test checks ABI sizes and alignment, process
ID, overflow, a synchronous mutable test event, cancellation, a managed exception, panic containment, reentrant
access to the independent counter, and calls from multiple threads.
The fixture also subscribes to the existing Rust `EventBus` in a test and applies the returned
damage and cancellation there; no `Session` gameplay path is connected to this prototype.

The test fixture is not a plugin loader, event bus integration, native service registry or
game API. Its reentrant atomic counter does not establish that a reentrant `Session` access is
safe. Real game-world calls need explicit thread and reentrancy rules. The prototype exposes
no handles or gameplay state. The CLR is not a sandbox; managed code can hang or crash the
server process, and no timeout can safely interrupt arbitrary in-process code.

The Windows x86-64 fixture can be exercised with an installed .NET SDK, using its official
`nethost.dll` path:

```powershell
./slforge/tests/run-inprocess.ps1 -Nethost 'C:/Program Files/dotnet/packs/Microsoft.NETCore.App.Host.win-x64/8.0.25/runtimes/win-x64/native/nethost.dll'
```

Use the path appropriate to the installed SDK. Tests skip the managed portion when the two
environment variables are missing. The test loads trusted native and managed libraries; an
incompatible assembly can violate the ABI. `cargo check` passed for Linux x86-64; the resulting
program has not been linked or run on Linux in this environment.

The release benchmark runs one million calls for Rust-to-Rust, Rust-to-managed,
Rust-to-managed-to-Rust, managed-to-managed and managed-to-Rust fixture calls. It reports
elapsed mean time and throughput; only managed-thread allocations in the two managed loops
are measured. It does not measure percentiles, native allocations, copied bytes, gameplay
properties, real plugin events or the performance of the future generated SDK. One run is not
a statistically stable comparison. The Rust-to-managed round trip also reads the process ID
and invokes an atomic operation, so its result is not a bare FFI transition cost.

On one Windows x86-64 run (Intel Core i5-11400F, Rust 1.99.1 release, .NET 8.0.25),
the script reported the following averages for one million iterations:

| Fixture | Mean ns/call | Calls/s | Managed-thread allocation |
| --- | ---: | ---: | ---: |
| Rust → Rust identity | 1.23 | 810,635,538 | not measured |
| Rust → C# identity | 5.04 | 198,357,599 | not measured |
| Rust → C# → Rust probe | 19.81 | 50,469,110 | not measured |
| C# → C# identity | 1.63 | 613,233,581 | 0 bytes |
| C# → Rust atomic callback | 11.37 | 87,921,363 | 0 bytes |

These are measurements of this fixture only, not promises about game performance. They were
captured in one run without CPU isolation; repeated runs can vary substantially.

The old process bridge/host has been removed from the active runtime path. Remaining work is tracked
by the SLForge migration checklist: complete real Session event coverage, safe game API call points,
generational handles/facades, service ABI coverage, unload/reload/callback-release verification,
real gameplay integration tests, and Linux/Windows runtime validation before declaring production
completion.

## Proposed rules for the server integration

These rules are a design for the remaining integration, not capabilities of the prototype:

- Run gameplay calls on the server thread. Reject calls from other threads until a separately
  designed dispatch API is available; do not silently create a second world.
- Copy an event's small ABI value for the duration of a callback. While a game operation holds
  a mutable borrow of `Session`, reject callbacks that would access the same state again.
  Independent native services may be reentered only when their own borrowing rules permit it.
- Keep stable host trampolines for the process lifetime. Resolve plugin handlers within the
  managed host and remove them before requesting collectible context unload. Reject unload
  during callbacks; acknowledge that outstanding managed references can prevent collection.
- Strings and arrays use explicit pointer and length, are borrowed only during a call, and
  never transfer ownership implicitly. Strings are validated as UTF-8. Variable-size output
  requires caller-owned storage and documented capacity/error behavior.
- Entity references need an ID plus generation and a round/server epoch tied to the existing
  authoritative lifecycle. Validate each use against the actual server object; do not retain
  entity pointers or introduce a second authoritative component registry.
- Catch Rust panics and managed exceptions at each FFI boundary and return a defined error.
  This does not make arbitrary in-process plugins safe or allow a hung callback to be stopped.
