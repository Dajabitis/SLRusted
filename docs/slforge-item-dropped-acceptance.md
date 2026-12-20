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
- Confirm old 16/24/32/40-byte prefixes still work without this registration
  and full 48-byte prefixes include it. Check malformed/null rows, unknown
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
