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

The host is trusted code, not a sandbox. It has no general game API, remote admin command API,
durable player handles, automatic host restart, complete unload verification, LabAPI or EXILED
adapters, or Harmony integration. If a callback never returns, the retired child may remain
running: the server does not forcibly terminate it without authorization. When a delayed
callback does return, closing the input stream asks the host to disable plugins and exit.

The AnacondaFullRP project targets .NET Framework 4.8.1 and references LabAPI, EXILED,
Harmony and Unity/game assemblies. The .NET 8 host does not establish compatibility with
that environment. No original plugin is classified compatible without a build and behavior
check. Harmony on managed IL does not patch Rust functions.
