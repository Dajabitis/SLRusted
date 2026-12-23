# ADR-WP0-01..09 — Lead decisions on the Stage 5 MVP event batch

- Date: 2026-12-23 (night shift)
- Decider: SDK Lead
- Status: **ACCEPTED as static contract-planning decisions**
- Input: `docs/nextgen/stage5/wp0-event-batch.json` (status: proposal) and the companion narrative. This file is the authoritative acceptance record; the JSON remains the proposal of record.
- Scope: design and reservation decisions only. **No runtime acceptance, no event activation, no route allocation.** Runtime labels stay NOT RUN.

## Decision summary

| ADR | Decision |
|---|---|
| WP0-01 | **Accept.** Reserve EventKind 79..358 for the 280 P3-MVP events in `events.v3.json` file order, append-only. No routes or public methods are allocated with these numbers. |
| WP0-02 | **Accept.** EventKind numbers are reservations only. A kind becomes active only after Stage 4 runtime acceptance and a real ingress exists. The batch does not change runtime labels. |
| WP0-03 | **Accept.** Payloads use a pure DTO/snapshot layer: existing stable SDK value types first (`PlayerIncarnationIdentity`, `EntityHandle`, snapshots/enums per the proposal), new shared DTOs only for `ItemRef`, `AttachmentIdentifier` and `Color`. BCL/geometry types may use `System.Numerics`. No live SDK objects cross the boundary. A4's 46 new value types are not accepted wholesale. |
| WP0-04 | **Accept.** Preserve nullability; collapse only same-canonical-type unions. Resolve ambiguous width/semantic unions as unresolved. `DAMAGE_DOOR.PRE.Player` is `PlayerIncarnationIdentity?` (not handle-based `PlayerIdentity?`). `RoundWinner` is used for both `ROUND.END` leading-team/winner spellings. |
| WP0-05 | **Accept with a single standard for all 682 events** (detail below). |
| WP0-06 | **Accept.** Do not invent engine enums; a raw-int fallback is flagged unresolved. Complex engine objects require snapshot/handle DTOs before generation. A4's enum value inventories and new DTO shapes remain open until reconciled. |
| WP0-07 | **Accept.** Existing IDs, aliases, kinds, routes and public names stay intact. All 59 already-allocated MVP kinds remain identities. All 280 new public names remain provisional until a separate naming ADR. Keep v3 public name `InventoryDryFireWeapon` over the catalogue spelling. |
| WP0-08 | **Accept.** Do not allocate P3.1 or P4 kinds in WP-0; they stay `eventKind: null` pending a separate decision. |
| WP0-09 | **Accept.** Event identity uses existing `PlayerIncarnationIdentity`; handle-based `PlayerIdentity` is not the event actor identity. A4's canonical alias groups (incarnation and decomposed ids, warhead `IsAuto`/`Automatic`, round `LeadingTeam`/`Winner`, summary flags) stay source-named in the batch and need a separate explicit alias-generation decision; they are not silently applied. |

## Binding cancellation standard (ADR-WP0-05)

The same pre-event contract shape applies to every cancellable event, including all domains:

- **`IsCancelled`** — read-only persisted flag. It is authoritative. It is **not** computed as `!IsAllowed`.
- **`IsAllowed`** — `get; set;`, writable only on catalog-marked cancellable pre events. Setting it to `false` cancels (same as `Cancel()`). Setting it to `true` never un-cancels an event that is already cancelled. `veto_only` events expose no other writable payload values.
- **`Cancel(string? reason = null)`** — canonical cancellation method on typed pre-event args. It is not serialized and has no side effect outside its handler's staged copy.
- **`CancelReason`** — first non-empty reason wins; later reasons do not overwrite it.
- Cancellation is sticky per handler and survives later handlers; it is reflected in the handler's own `IsCancelled`. A veto blocks commit and post dispatch. Faults are isolated and do not count as a veto.
- Post, state and lifecycle payloads are read-only and expose no cancellation control.
- Each handler receives a staged copy of writable fields. Only catalog-marked mutable fields are writable. Mutable snapshot/object fields need a replacement DTO (or per-field draft) before generation; otherwise they remain unresolved.

A4's task-67 text used `IsCancelled = !IsAllowed` with no reason. That wording is superseded by this decision and must be revised; no per-domain exception is allowed.

## What this does not authorize

- It does not apply the 79..358 reservation to `events.v3.json` or regenerate contracts yet. The source patch must land with a compiled, tested change set once a compute slot is released.
- It does not mark any WP-0 event IMPLEMENTED or enable a route.
- It does not resolve the 237 remaining unresolved field types (142 events) in the current proposal. Those must be resolved before payload generation for those events. The acceptance was written against an earlier 275/151 count; no EventKind, identity, ordering, route or public-name decision changed.

## Follow-up owners

- A2 (contracts-codegen): add the acceptance header/status to its narrative; keep the batch JSON as proposal; prepare the source-reservation patch for the post-slot window.
- A4 (lifecycle-scheduler): revise task-67 cancellation wording and continue task-75 under this standard.
- A1 (event-runtime): use this standard in WP-1 and the time/ownership matrix.
- Lead: verify the post-slot patch compiles and the reservation does not activate routes.
