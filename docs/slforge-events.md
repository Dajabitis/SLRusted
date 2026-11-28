# Event status

The canonical Rust bus exposes connection opening, opened and closed, `PlayerAdded`,
`PlayerJoined`, `PlayerLeaving` and `BeforeDamage`. The managed host receives the player and
damage events. `PlayerAdded` happens before online authentication; `PlayerJoined` is after
successful online authentication, or after creation in offline mode. These events concern real
connections, not dummies. A scene reload removes and subsequently recreates player objects;
connection, player and network IDs are not durable references.

`BeforeDamage` runs once in the `Session::deal_damage` path after protection and initial
adjustments and before the anti-SCP-207 modifier. It does not cover direct kills or every health
change. Managed handlers may call `SetDamage` with a finite value between 0 and 1,000,000, or
`Cancel`. An unchanged native instant-kill sentinel is preserved. The event has not been
mapped to LabAPI or EXILED semantics, and no after-damage event is implemented.

Managed events run in ordinal plugin-ID order. Exceptions discard that plugin's modifications;
later plugins still run. Timeout or host failure retires the bridge and leaves Rust's original
event unchanged. The game thread can wait up to the configured event timeout for each call.
