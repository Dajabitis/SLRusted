# SLForge: in-process architecture

SLRusted remains authoritative. SLForge is an opt-in, in-process managed plugin host loaded into
the server process through `nethost`/hostfxr. There is no child process, no JSON/stdin/stdout
bridge, and no IPC transport. Managed plugins run in the same address space and are called
through a C ABI.

## Boundaries

- Rust owns authoritative game state. `sl-net::World` owns network objects and
  `sl-game::Session` owns gameplay systems. SLForge does not create a second world or ECS.
- The managed host is loaded once per server process lifetime/startup configuration. Plugins are
  loaded into collectible `AssemblyLoadContext`s inside that host.
- All managed dispatch happens on the server thread. Calls from other threads are rejected.
- Managed exceptions and Rust panics must not cross the ABI. Each boundary catches and returns a
  defined error/status.
- This is not a sandbox. Managed code can hang or crash the process.

## ABI

The in-process ABI is versioned (`AbiVersion == 1`). Rust resolves `UnmanagedCallersOnly` exports
from `SLForge.InProcess.EntryPoint`:

- lifecycle: `StartHost`, `StopHost`, `HostCommand`, `SetServiceDispatch`, `SetGameApi`
- events: `HostConnectionOpening`, `HostConnection`, `HostPlayer`, `HostDamage`

Event payloads are small C-layout structs passed by pointer for the duration of the synchronous
call. Damage and connection-opening handlers may mutate/cancel the event value; Rust validates the
returned value before applying it.

Service calls use a compact binary ABI (`slforge_modules::abi`) over byte buffers, not JSON.
Rust exposes `ServiceCallFn`/`ServiceDrainFn` function pointers; managed `SlForgeNative.Invoke`
calls them directly. Service events are drained after calls and dispatched to managed subscribers.

The Game API is a C struct of function pointers (`GameApi`) installed with `SetGameApi`. It
exposes handle lookup and minimal player/object operations. Calls are allowed only when Rust has
entered a game API context and reentrancy rules permit it.

## Reentrancy and game-state access

`BeforeDamage` is dispatched while session damage processing holds mutable game state. During this
callback the host sets reentrancy to event-only: event mutation/cancellation is allowed, but game
API calls return "game state not available". Rust also gates game API access on an explicit
context (`enter_game_api`/`exit_game_api`) around selected safe dispatch points. This is a safety
boundary, not a general reentrant game API.

## Handles

Managed code receives transient IDs in events, but game API operations use generational handles.
Player handles are keyed by connection ID with a generation bumped when the player is removed.
Object handles are keyed by net ID with generation tracking in the SLForge runtime context.
Stale or invalid handles are rejected; no raw pointers/refs to Rust game objects cross the ABI.

## Services/modules

`slforge-modules::GameApp` is a service registry for statically linked Rust modules and explicitly
declared contracts. Native contracts are exported by `slforge-export` into C# SDK assemblies that
call `SlForgeNative.Invoke` with typed ABI encoding. C# modules can register managed services during
startup; generated/attribute-marked service proxies can be resolved through `IServiceAccess`.

## Current status

Connected real events: connection opening/opened/closed, player added/joined/leaving, before
damage. The managed host supports load/unload/reload/list commands, service dispatch/drain, and a
minimal Game API. Real-plugin compatibility, Harmony/LabAPI/EXILED adapters, sandboxing, and a
complete gameplay API are not implemented.
