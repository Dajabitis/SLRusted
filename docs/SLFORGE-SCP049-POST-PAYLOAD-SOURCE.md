# SCP-049 committed conversion value projection (source-only)

Exact direct base 173d0d0a. This change is four additive source leaves with no
C layout, slot, negotiated flag, owner, registration, SDK change, ABI change
or route implementation/credit. Named reference candidate 4c785d8b is unchanged;
it is an independent test-only stock fixture, not a result of this candidate.

## Boundary

Named NativeResurrectionIdentityV1.Valid in Scp049ResurrectionBridge.cs
requires positive NetId/incarnation and nonnegative connection, plus reserved
zero, independently for Doctor and Revived. Preserve the full signed PlayerId
(including zero) and both u64 incarnations without loss. Connection zero is not
a missing sentinel. Unlike the scalar Jailbird/Micro-HID observation policy,
an incomplete SCP-049 actor rejects the entire pair. Rust copies only the
captured event values into the existing Greenfield PlayerIdentityV1 with
reserved zero. Managed decoding repeats validation in that existing record
and materializes the existing SDK2 Scp049ResurrectionCompletedEvent with
Doctor and Revived in their original order. Check value types and both sides'
negative cases independently. No lookups, resolver or privileges; the payload
has no relationship/veto side effects.

Named's value boundary does not compare the two tuples. Do not invent a
new relationship, equality or runtime role check at this boundary. The cold
synthetic equal-field compatibility test is **not stock self-conversion**:
the real doctor is living SCP-049 while the native target pre-commit is an
eligible spectator, so the two roles cannot be the same actor for the tested
normal Class-D/zombie paths. Actual independently distinct copied lives,
incarnation freshness and role/corpse ordering belong to the stock witness.

## Producer phase and future composition

Use only the existing native Scp049ResurrectionCompleted after-only fact in
crates/sl-game/src/session/scp049.rs. Its single Session owner calls the real
role-change boundary, returns on veto/replacement, and only after committed
role, corpse world removal, reward and optional reposition copies the two
identities and publishes. RoleChangeCompleted precedes the outcome. A start,
progress/stop RPC, limit refusal, stale corpse, normal role change, cancelled
conversion and failed/vetoed assignment are not outcome producers. This
projection neither calls Session nor duplicates rules; no #6 resolver or live
actor is required. The exact Named fixture records true stock role/corpse
and Mirror phases on a separate test trajectory, not on this cold boundary.

Once explicitly reserved by root on an admitted base, add these values to
the generator/feature path without copying the old Named unmanaged layout.
Existing owner/admission and ScopedNotification enforce current owner and
return InvalidInput without dispatch if either value is malformed. Use
existing lazy GameNotifications delivery with a static materializer and
HasScp049ResurrectionSubscribers/DispatchScp049ResurrectionTyped, cost
scp049_resurrection_completed. No synthetic role dispatch, owner queue
addition, or changes to EventKind: this is an optional unnumbered route.
Only register VerifyScp049ResurrectionPostPayload and the native test module
during root composition. After that verify full committed stock pairs and
owner retirement on exact Windows/Linux with installed current plugins and
distinct active/idle/actual-off controls, old-offer/refusal/Stop ACK and prior
prefix buffer checks. No slot or offset is proposed or reserved by this leaf.
