# SLForge event status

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