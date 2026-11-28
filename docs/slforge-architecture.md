# SLForge: current state and boundaries

SLRusted remains authoritative. An opt-in .NET 8 child process loads SDK plugins; a bounded
request/response bridge forwards views of events from the existing `MirrorServer` Rust event
bus. `PlayerAdded`, `PlayerJoined`, `PlayerLeaving` and `BeforeDamage` are connected to real
server paths. The damage event can cancel or replace the damage that Rust applies. The
connection events are not forwarded to managed code. Plugins are called in ordinal ID order.

The bridge uses a single worker thread for the child's standard streams. The game thread waits
up to the configured event deadline. A timeout, invalid response or transport failure retires
the bridge; its answer is discarded and the original game action proceeds. Subsequent events
do not wait on that host. Loading, reloading and shutdown use a separate deadline. Plugin
exceptions are isolated to the handler, and changes made by a handler that throws are discarded.

## Experimental modules and service contracts

`slforge-modules` provides a registry of statically linked Rust modules and their explicitly
declared services. `GameApp` is a service registry, not a game world or ECS. The existing
`sl-net::World` owns network objects and `sl-game::Session` owns gameplay systems. This project
does not currently use `bevy_ecs`. No player, component, physics, inventory or transform APIs
are exposed through the example service. Future facades must use the existing server state and
gameplay paths rather than introduce another authoritative copy.

C# `SLForgeModule` instances register managed services during startup. A manifest can declare
`dependencies` and `sharedAssemblies` arrays. Load providers before consumers (automatic
discovery currently follows directory name order); unloading a provider with active dependents
is refused. Shared contract DLLs are loaded into the default context, must have identical
assembly identity and bytes, and cannot be unloaded separately. A plugin retaining managed
references can prevent its collectible load context from being reclaimed; completion of GC
unloading is not verified.

Native modules explicitly describe exported methods, DTOs and events. The exporter generates
and builds a real .NET assembly for the declared contracts:

```powershell
cargo run -p slforge-modules --bin slforge-export -- target/slforge-generated slforge/SLForge.SDK/SLForge.SDK.csproj
cargo build --release -p slrusted
./slforge/tests/run-unified.ps1
```

The last command requires locally generated server data and exercises a real server process,
the C# weather service and plugin, the generated counter DLL and its Rust implementation.
The generated API supports a limited set of scalar types, enums, DTOs and read-only lists; arbitrary
Rust types, component registration, properties and general object handles are not generated.
The counter includes a bounded snapshot collection; it is a snapshot, not a live synchronized
list. Only modules linked and registered in `register_builtin_modules` are available. Calls are
queued and run on the game thread; native services must return promptly. Managed calls are
asynchronous and expire after five seconds. Never synchronously wait for a remote call from a
plugin callback: the game thread must regain control to execute it. Event queues are bounded;
invalid or excess events are logged and dropped. These APIs are experimental and trusted, not
a permissions boundary.

The host is trusted code, not a sandbox. It has no general game API, remote admin command API,
durable player handles, automatic host restart, complete unload verification, LabAPI or EXILED
adapters, or Harmony integration. If a callback never returns, the retired child may remain
running: the server does not forcibly terminate it without authorization. When a delayed
callback does return, closing the input stream asks the host to disable plugins and exit.

The AnacondaFullRP project targets .NET Framework 4.8.1 and references LabAPI, EXILED,
Harmony and Unity/game assemblies. The .NET 8 host does not establish compatibility with
that environment. No original plugin is classified compatible without a build and behavior
check. Harmony on managed IL does not patch Rust functions.
