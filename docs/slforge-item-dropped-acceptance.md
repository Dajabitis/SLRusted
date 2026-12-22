# SLForge ItemDropped acceptance (not executed)

Source baseline: the pickup worktree at 627e861a; staged drop is a separate
experiment. The committed native edge is PendingItemEvent::Dropped in the
existing pending-item flush. It is not a request, a veto, or ItemRemoved. The
existing Named route remains unchanged and required by the default Named/ABI22
deployment.

The generated Greenfield Cdecl slot is optional, appended after the empty-roster
proof, and not a reason to reject a historical prefix. For a live nonempty
owner the Rust scoped registration uses only the negotiated slot; for a proven
sealed-empty owner it is omitted completely. This does not claim per-event
dynamic interest. Game ingress borrows one scalar snapshot, validates only
the drop fields, and delivers through the existing notification pipeline. The
SDK catalog key aliases the earlier subscription API.

## Wire compatibility and quarantine

Byte 40 belongs to the existing optional three-argument staged BeforeDamage
signature (input and proposal), and byte 48 belongs to the optional
two-argument ItemDropped callback. The Drop provider leaves byte 40 null:
this experiment does not enable BeforeDamage. A 40-byte peer has neither
slot; a 48-byte canonical peer may have BeforeDamage, never Drop; a 56-byte
peer may have Drop. Slot shape and ordinal are checked against the reviewed
BeforeDamage schema, not inferred from peer size alone.

**Do not compile, deploy or pair binaries from superseded draft 917533e3.**
That unbuilt draft put ItemDropped at byte 40, where BeforeDamage belongs
under the same ABI major; a mixed callback can use the wrong signature.
Discard all draft binaries if any were built elsewhere. Separate isolated
worktrees are not endorsing arbitrary sibling binary combinations. Keep
the compatibility check pinned to the canonical BeforeDamage prefix.

## Prepared normal command fixture (not executed)

The ignored Rust selector in drop_boot.rs uses the real Session on_drop
command with a stock Medkit and an ordinary owner Session update, not the
SDK wrapper or a synthetic event. It independently checks inventory, pickup
world state and native bus rows; phase-local cost snapshots and stdout
markers bind both managed callbacks to the first drain. It repeats the stale
command and checks a new native drop after managed stop.

verify_item_drop_boot.py hashes the exact pinned native test product,
separate Named and Greenfield products, shared pickup harness data, and
one FixturePlugin.dll used by both subscribed arms. It reuses the same
boot_provenance.py verifier; the sealed-empty arm uses the pinned
Greenfield product without the plugin. SCP-914 remains a separate future
gate, not covered by this fixture.

## Required evidence before retiring the Named route

- Pin the candidate revision, binary provenance, owner choice, config and one
  unchanged compiled plugin DLL. Run matched Named and Greenfield arms with
  neither host being an implicit fallback for the other. Inspect actual route
  registration, and compare the two evidence logs, not just symbol shape.
- Start with a verified inventory item and request a normal drop via the real
  game entry point. Capture first committed inventory departure and pickup
  creation, then compare event commit tick and the exact callback sequence and
  fields (connection, net/player ID, incarnation, serial, type, pickup ID,
  reason) across arms. Verify exactly one delivery per registered handler.
- Run a genuine SCP-914 item-departure case that produces pickup ID 0, and a
  removal-without-drop case; validate actual game reason and no event for
  rejected/uncommitted requests. Ensure one gameplay commit is not counted
  twice through the Named export plus the Greenfield table.
- Compare no-handler, typed-only, legacy-only and both on one plugin.
  Distinguish two intentional handlers from duplicate invocation. Confirm old
  and catalog subscribe APIs share channel order and disposal, typed priority
  matches Named, the legacy virtual follows typed handlers, and failures do
  not block a neighboring plugin. Compare empty sealed versus nonempty owner.
- Confirm old 16/24/32/40-byte prefixes still work without this registration,
  48-byte canonical prefixes expose only the optional staged decision
  (no Drop), and full 56-byte prefixes can include Drop. Check malformed/null rows, unknown
  owner and out-of-range reason, exact tail boundaries and normal cleanup.
- After stop, confirm an actual native drop can still commit but cannot reach
  the retired managed owner. Include failed startup rollback if registration
  fails at any later slot. Record actual lifecycle and compatibility results
  independently from the gameplay log.
- Remove old implementation only after deployment switch and evidence for
  every supported Named/ABI22 dependency; keep existing release pins intact.
  Other legacy Host retirement gates still apply independently.

Prepared: source changes, generated append-only ABI, historical prefix fixture
and managed malformed-row/offer assertions. Not executed: Rust/C# compilation,
the fixtures, actual server/client runs, or benchmarks.
