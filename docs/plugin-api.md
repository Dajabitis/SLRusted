# Rust event API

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
- `BeforeDamage`: in `Session::deal_damage`, after god mode and spawn protection checks and
  initial damage adjustments, before the anti-SCP-207 modifier and damage application.
  Cancellation prevents the damage path from committing. `set_damage` accepts finite,
  nonnegative replacements up to the API safety bound `MAX_PLUGIN_DAMAGE`; an unchanged
  original can be the game's instant-kill sentinel.
  This hook does not cover every possible health change or promise LabAPI ordering.

These events carry a local connection ID, not a durable player identity. A network driver
must continue polling its send phase to perform queued disconnects. The standalone
`slrusted` binary does not discover, load or configure external plugins; registering a
handler currently requires embedding `sl-net` or modifying the server's Rust integration
and rebuilding. The experimental standalone C# host is not connected to this bus; there is no
bridge, stable dynamic-library ABI, integrated plugin lifecycle manager, hot reload,
WASM/Lua host, player/item wrappers or full LabAPI event compatibility. Gameplay events
other gameplay events and their cancellation rules remain to be implemented and validated separately.

```powershell
cargo test -p sl-plugin-api
cargo test -p sl-net --test loopback cancelled_connection_is_disconnected_before_mirror_scene
```
