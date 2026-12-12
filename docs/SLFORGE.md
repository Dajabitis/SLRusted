# SLForge — C# plugin SDK and native services

**Current contract, not a new implementation.** SLForge exists; development of new modding features is deferred until the owner closes Phase 2 and authorizes work. The managed host is optional and disabled by default. Historical Windows/Linux managed fixtures passed in earlier revisions, not proof of current 15.0 arbitrary plugin compatibility. The following architecture/lifecycle guidance consolidates the checked-in documentation and the December 10 handoff. Read the actual SDK and ABI before depending on an example.

## SLForge: in-process architecture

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


## SLForge installation

The dedicated server creates `SLForge` under its selected AppData root,
including when SLForge is disabled.

```text
SLForge/
  slforge.toml
  plugins/{global,port}/
  modules/{global,port}/
  dependencies/{global,port}/
  configs/{global,port}/
  data/{global,port}/
  logs/{port}/
```

Build the existing .NET 8 host and set `enabled = true`, `host` and
`nethost` in `SLForge/slforge.toml`. The native hosting library is
`nethost.dll` on Windows and `libnethost.so` on Linux. The paths in this
file are relative to the SLForge directory. Explicit legacy `[slforge]`
fields in `slrusted.toml` keep their precedence and path interpretation.
Restart to switch layouts or enable the host. The disabled server starts
without .NET.

Put each managed plugin in its own child directory under `plugins/global`
or `plugins/<port>` with its DLL and `plugin.json`. The manifest
declares the plugin ID, entry assembly and type, SDK API version, optional
plugin dependencies and optional shared contract assemblies. The loader orders
components by declared plugin dependencies. Global scope wins duplicate IDs.
Modules implemented as managed SDK plugins follow the same manifest contract.

Managed assembly probing uses the package resolver and plugin directory.
Port-scoped plugins can also resolve assemblies from `dependencies/<port>`
and then `dependencies/global`. Global plugins use the global directory.
Use the same contents and identity wherever a shared contract is repeated.

The SDK exposes `ConfigurationDirectory` and `DataDirectory` for a scoped
plugin. `LoadOrCreateConfig<T>(defaults)` writes `settings.json` on
first use and then returns the existing operator settings. The existing
EventBus and lifecycle run on the server owner thread. SLForge components
run with the privileges of the dedicated-server process.

The `modules` directories reserve locations for out-of-tree Rust modules.
Built-in Rust modules still register through the existing GameApp and C
service ABI. Arbitrary DLL and SO discovery, dynamic native registration
and native hot unload are pending a versioned loader contract. No files
are fetched from the internet by SLForge.


## SLForge managed plugin lifecycle

SLForge loads managed plugins in-process through `nethost`/hostfxr. It is opt-in and disabled by
default.

## Build

```powershell
dotnet build slforge/SLForge.SDK/SLForge.SDK.csproj -c Release
dotnet build slforge/SLForge.InProcess/SLForge.InProcess.csproj -c Release
cargo build --release -p slrusted --locked --jobs 2
```

For generated native service SDKs:

```powershell
cargo run --locked --jobs 2 -p slforge-modules --bin slforge-export -- target/slforge-generated slforge/SLForge.SDK/SLForge.SDK.csproj
```

## Configuration

`slrusted.toml`:

```toml
[slforge]
enabled = true
host = "slforge/SLForge.InProcess/bin/Release/net8.0/SLForge.InProcess.dll"
nethost = "nethost.dll" # or libnethost.so on Linux
plugins = "plugins"
```

`host` points to `SLForge.InProcess.dll`. `nethost` points to the platform `nethost` library.
`plugins` is a directory containing plugin subdirectories.

## Plugin layout

Each direct child directory under `plugins` with `plugin.json` is discovered on startup. Discovery
order is directory-name order; load providers before consumers.

`plugin.json` fields:

- `id` - unique plugin ID.
- `entryAssembly` - assembly file name inside the plugin directory.
- `entryType` - type deriving from `SLForge.SDK.Plugin`.
- `apiVersion` - currently `1`.
- `dependencies` - optional array of plugin IDs that must already be loaded.
- `sharedAssemblies` - optional array of contract DLL file names loaded in the default context.

The entry type may derive from `SLForge.SDK.SLForgeModule` to register managed services during
startup. Shared contract assemblies must have identical identity and bytes across plugins; they
are not unloaded separately.

## Commands

Server console:

```text
slforge list
slforge load <directory>
slforge reload <id>
slforge unload <id>
```

`load` accepts a single direct child directory name under the configured plugin root.

## Behavior and limits

- Plugin callbacks run synchronously on the server thread.
- Lifecycle operations are rejected during callback dispatch.
- Plugin exceptions are caught and logged; a throwing handler does not unload the host.
- `BeforeDamage` and `ConnectionOpening` can mutate/cancel event data through the ABI.
- Game API calls are available only in contexts where Rust has explicitly enabled them; during
  `BeforeDamage` reentrancy, game API calls are rejected.
- Unload removes the plugin from dispatch and requests collectible ALC unload. Collection is not
  guaranteed if managed references remain.
- The host is trusted code, not a sandbox. No timeout can safely interrupt arbitrary in-process
  managed code.


## SLForge event status

The canonical Rust event bus (`sl_plugin_api::EventBus`) exposes connection opening, connection
opened, connection closed, `PlayerAdded`, `PlayerJoined`, `PlayerLeaving`, and `BeforeDamage`.
The in-process managed host receives all of these events.

## Semantics

- `ConnectionOpening` is dispatched before a connection is registered. Managed handlers may cancel it.
- `ConnectionOpened`/`ConnectionClosed` reflect Mirror connection registration/removal.
- `PlayerAdded` happens before online authentication; `PlayerJoined` is after successful online
  authentication, or after creation in offline mode. These events concern real connections, not
  dummies.
- A scene reload removes and subsequently recreates player objects; connection, player and network
  IDs are transient identifiers, not durable handles.
- `BeforeDamage` runs once in the `Session::deal_damage` path after protection and initial
  adjustments and before the anti-SCP-207 modifier. It does not cover direct kills or every health
  change. Managed handlers may call `SetDamage` with a finite value between 0 and 1,000,000, or
  `Cancel`. An unchanged native instant-kill sentinel is preserved.

## Dispatch behavior

- Managed events run synchronously on the server thread in ordinal plugin-ID order.
- Exceptions in a managed handler are caught and logged; that handler's changes to the current event
  are not trusted beyond what Rust validates. Later plugins still run.
- There is no IPC timeout/retired bridge. The host is in-process; a hung callback blocks the server
  thread and cannot be safely interrupted.
- `BeforeDamage` runs while `Session` damage state is mutably borrowed. The Game API is unavailable
  during this callback (reentrancy guard). Event mutation/cancellation remains available through
  the event ABI.

## Not implemented

No after-damage event, no LabAPI/EXILED event semantics mapping, and no general async event model.
Connection and player events are forwarded as simple IDs; richer snapshots/handles require explicit
game API context.

## Rust event API

`sl-plugin-api` provides an in-process, type-directed event bus for trusted Rust code
linked into an embedding application. `sl-net::MirrorServer::plugin_events()` exposes one
bus per server instance. No handlers are installed by default.

```rust
use sl_net::{MirrorServer, ServerConfig};
use sl_plugin_api::{Cancellable, ConnectionOpening, RegistrationExhausted};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

fn main() -> Result<(), RegistrationExhausted> {
let allow_connections = Arc::new(AtomicBool::new(true));
let policy = Arc::clone(&allow_connections);
let mut server = MirrorServer::new(ServerConfig::default());
let subscription = server.plugin_events().subscribe::<ConnectionOpening>(move |event| {
    if !policy.load(Ordering::Relaxed) {
        event.cancel();
    }
})?;

// To remove the handler later:
assert!(server.plugin_events().unsubscribe(subscription));
Ok(())
}
```

Handlers run synchronously on the calling server thread. Higher priorities run first; handlers
with equal priority run in registration order. `subscribe` uses priority zero. A caller can
create a group using `new_group`, pass it to `subscribe_with_priority`, and remove all of its
handlers across event types with `unsubscribe_group`. A group is an explicit cleanup mechanism,
not a plugin manager or an automatic lifetime guard. Cancellation
is monotonic and does not stop later handlers from observing the event. Subscriptions remain
active until explicitly removed or the bus is dropped; tokens cannot remove a subscription on
another bus. Handlers must be `Send + Sync`, and can hold shared state using `Arc` and
synchronization primitives. A panic propagates to the caller; slow or faulty handlers can
block or crash the server. Only trusted, reviewed Rust code should be linked in.

The integrated events are:

- `ConnectionOpening`: after transport acceptance and basic Mirror capacity/ID checks, before
  registering a Mirror connection. Cancelling queues that peer for transport disconnect; it
  receives no Mirror scene or game `Connected` event.
- `ConnectionOpened`: after Mirror registration and queueing the game connection event.
- `ConnectionClosed`: after a registered Mirror connection is removed. A cancelled opening
  does not produce an opened or closed notification.
- `PlayerAdded`: after creation of a real player in the session, possibly before online
  authentication. `PlayerJoined` follows authentication online or creation offline;
  `PlayerLeaving` precedes removal on disconnect or scene reload. These events do not cover
  dummies, and their numeric identifiers must not be retained as durable handles.
- `BeforeDamage`: in `Session::deal_damage`, after god mode and spawn protection checks and
  initial damage adjustments, before the anti-SCP-207 modifier and damage application.
  Cancellation prevents the damage path from committing. `set_damage` accepts finite,
  nonnegative replacements up to the API safety bound `MAX_PLUGIN_DAMAGE`; an unchanged
  original can be the game's instant-kill sentinel.
  This hook does not cover every possible health change or promise LabAPI ordering.

These events carry a local connection ID, not a durable player identity. A network driver
must continue polling its send phase to perform queued disconnects. The standalone
`slrusted` can optionally load managed SDK plugins through the experimental
SLForge in-process host described above. It does not offer a stable dynamic Rust ABI,
WASM/Lua host, a comprehensive player/item API or LabAPI event compatibility. Other gameplay events
and their cancellation rules remain to be implemented and validated separately.

```powershell
cargo test --locked --jobs 2 -p sl-plugin-api
cargo test --locked --jobs 2 -p sl-net --test loopback cancelled_connection_is_disconnected_before_mirror_scene
```


## Source map and extension plan

Existing source: `crates/sl-plugin-api`, `crates/slforge-inprocess`, `crates/slforge-modules`, `crates/slrusted/src/slforge.rs`, `slforge/SLForge.SDK`, `slforge/SLForge.InProcess`, `slforge/examples/UnifiedPlugin`, `slforge/examples/Weather.Contracts`, `slforge/examples/Weather.Module`, `slforge/tests`. The SDK uses explicitly declared service contracts and binary ABI, not arbitrary conversion of Rust into C# source. The generated C# can expose contract types, calls, documentation and signatures; Rust retains implementation. Do not introduce a second codegen stack without a concrete reason.

| Proposed feature (not implemented by this documentation change) | Intended boundaries |
|---|---|
| C# generated Game API | Extend existing slforge-export with selected contracts, events, read-only snapshots, validated commands, stable ABI version and errors; handles with generation |
| Fake RPC / SyncVar | Typed visual calls to selected recipients; version-correct IDs/codecs/dirty bits, explicit expiry/removal, persistent overrides survive ordinary updates; never alter authority implicitly |
| ClientWorld | Known client prefab per-player/group spawn, update, destroy/hide/show, lifecycle cleanup, late join and reconnect; no arbitrary Unity assets/components, no implicit server physics |
| Background plugins | Immutable snapshots, bounded command queue at owner-thread point, budgets, cancellation, stale handle/result checks; do not give direct mutable Session/World access |
| DisplayKit / AdminToys | Consumers of addressed replication, potential composed visuals; no claim that arbitrary texture/mesh bytes can be rendered by stock client |
| Custom icons | Owner confirmed one keycard icon experiment historically; firearm, pickup and first/third-person visuals require own proof |
| Compatibility | LabAPI/EXILED adapters only after concrete plugin requirements; Harmony/native DLL/SO/WASM/Lua and native hot unload not promised |

### First minimal vertical slice after authorization

1. One explicit Rust service contract → existing generator → C# proxy → real fixture test and documentation. Verify ABI version, error handling, bounds and stale handles.
2. One known visual prefab, two recipients: A sees object and override, B does not. Update, remove override, reconnect A, late join B, restart; no cross-recipient leakage or authoritatively false state.
3. One background plugin through snapshot/command queue. Slow worker, queue full, stale handle, reload/unload, cancellation and ordering. Measure p95/p99 tick, queue and replication impact.
4. Disabled extension baseline must behave as before. Strict Vanilla / Extended is a proposed mode split, not current guaranteed configuration. Test extended experiments isolated offline; Central Server requires separate authorization.

Do not start this plan as part of Phase 2 or this documentation consolidation.
