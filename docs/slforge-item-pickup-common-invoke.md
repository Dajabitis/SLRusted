# ItemPickedUp: one managed compatibility invocation

The verified stock-search acceptance baseline is 22132bad0486c58f88d08847442b9671668d57a4.
Its pinned Windows test executable has SHA-256
db421953e24d6be1758239529502715aa852c7d44be07aa19ff52be353d1f5b8;
the one unchanged FixturePlugin.dll witness has SHA-256
cc3591a55da6d6ebb7008dfb4c2028ad4c2e49e54f0915c37e96632b0fd75d27.

Named and Greenfield used to invoke typed subscribers and then the legacy
virtual separately. The internal SDK helper now owns that sequence. Named
still decides whether the virtual is eligible using its cached override
flag; Greenfield still checks the bound legacy delegate's presence and
retains its own listener eligibility. The helper calls the same virtual
slot directly on the same plugin instance, with no new per-event delegate.
Both host-specific callback scope, error handling and measurements are
unchanged. No public SDK signature, wire format, startup default, required
Named binding, or ItemDropped implementation is changed.

Acceptance: rebuild the two managed products together and rerun the exact
stock Pickup scorer and the unchanged stock Drop scorer in Named, Greenfield
and sealed-empty Greenfield. Reuse the earlier executable and witness file
only if the native inputs, fixture source and public interface are unchanged.
Pin full new managed outputs and the same earlier native/witness hashes.
These headless checks do not authorize retirement of the Named ABI or claim
parity for all pickup sources, live clients, SCP-914, or performance.
