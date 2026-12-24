# SLForge NextGen — Stage 5 Full SDK Implementation Plan

Status: **PLANNED**. No Stage 5 runtime implementation is approved until Stage 4
is accepted with real Windows and Linux evidence. This document defines scope,
ordering, evidence rules and the work split. Domain-level inventories are in:

- `STAGE5-PLAYER-ROLES-EFFECTS.md` (A2)
- `STAGE5-INVENTORY-WEAPONS.md` (A3)
- `STAGE5-WORLD-ROUND-SERVICES.md` (A4)

## 1. Goal and honest starting point

The confirmed catalog is 682 event identities in
`slforge/nextgen/contracts/events.v3.json`; 339 are `P3-MVP` in
`slforge/nextgen/contracts/source/target-catalog.json` and 343 are `P3.1`/`P4`.
A generated type is not an implementation. Stage 5 is complete only when a
contract has a typed public SDK surface **and** a real runtime path that can be
executed and observed on the Greenfield host, with evidence.

State at the start of the night shift (2026-12-23):

| Measure | 682 catalog | 339 MVP |
|---|---:|---:|
| Have an allocated `EventKind` | 78 | 59 |
| Have a legacy SLForge route/event mapping | 83 | 61 |
| `implemented: true` (real runtime path) | 2 (`BeforeDamage`, `AfterDamage`) | 2 |

The 78 allocated kinds cover 59 MVP and 19 `P3.1` identities. Of the 280 MVP
identities with no allocated kind, many have a legacy SLForge event and can be
bridged from an existing ingress; the rest require new native ingress. That
split is the central scheduling constraint of Stage 5.

## 2. Prerequisites (hard gates)

1. Stage 4 S4-01..S4-06 accepted with Windows and Linux runtime evidence on a
   clean commit. In particular the supported registration path must be proven
   at runtime, not only static.
2. The Lead's exclusive compute lock and a Sem release confirmation.
3. Baseline preservation: Stage 1–3 tags and accepted evidence are not rewritten.

No mass implementation starts before S4-01 runtime is confirmed. Independent
contract preparation (identity inventories, payload audits, design and test
planning) may proceed in parallel.

## 3. Architectural requirements for every event wave

- **One dispatch model.** `EventBus` gains a typed generic subscription path for
  each enabled kind, preserving generation ownership, deterministic ordering,
  cancellation where the contract says so, exception isolation and staged
  rollback for mutable pre-proposals. Post/state snapshots are immutable.
- **Explicit opt-in.** Events that do not opt in to global ordering keep the
  documented per-plugin ordering; the default is never silently changed.
- **Single state owner.** Native Rust remains the sole authority for HP, world
  state and commits. C# may propose, validate and observe; it must never keep a
  second authoritative store or apply an action twice.
- **Generation safety.** All subscriptions, handles and timers are bound to a
  plugin generation; unload and reload revoke them. No static registration
  survives unload.
- **Typed failures.** The caller receives `OperationResult`/typed status for
  stale, cancelled, rejected, invalid and internal faults. No fake success
  payloads.
- **ABI discipline.** Additive only. New wire fields/routes require an ADR,
  version bump and old-wire default behaviour. Prefer reusing existing ingress.
- **Public-only plugin access.** Plugins use the public SDK surface; the lab
  must not access host internals or use reflection.

## 4. Workstreams

| Workstream | Owner | Deliverable |
|---|---|---|
| W0 Core dispatch | A1 + A2 | Generic `EventBus` enabled-kind path, args-kind registry, full test parity with the damage slice |
| W1 Native/SDK ingress | A1 + domain owners | Route each supported contract to a real ingress; classify reused vs new hooks; ABI ADR for any new event kind |
| W2 Domain surfaces | A2/A3/A4 | Typed public SDK surfaces, commands, services, snapshots and handles for player/roles/effects/damage, items/inventory/weapons, world/round/admin/warhead |
| W3 Plugin lab | A5 | Ten real plugins using only the public SDK, conflict/cancel/fault/reload scenarios |
| W4 Verification | A6 | Coverage, plugin test matrix, runtime evidence, regression and acceptance labels |
| W5 Developer docs | A5 + Lead | Developer guide, migration notes from legacy events, unsupported/known-gap list |

## 5. Wave ordering

Wave 1 — the 59 MVP contracts with allocated EventKinds. Implement the generic
dispatch path and bridge to the existing ingress; prove one complete vertical
path per domain before scaling the table.

Wave 2 — the remaining MVP contracts that have an existing legacy SLForge event
but no allocated kind. Add allocation/route metadata only where a real ingress
exists; do not allocate a kind with no dispatcher.

Wave 3 — MVP contracts requiring new native ingress, grouped by capability:
damage/health, roles/spawn, item use/pickup, inventory, facility/world props,
round flow, warhead, effects, admin. Each group gets an ADR for new kinds,
native callbacks, proposal semantics (mutable vs veto-only vs read-only), and a
per-group test set.

Wave 4 — the remaining confirmed `P3.1` catalog by the same rules.

P4/review identities stay non-stable unless a separate ADR resolves their name
and contract. They count as catalog coverage only after that decision.

## 6. Per-event acceptance checklist

- [ ] Contract identity, payload fields and mutability match the confirmed
      target; no silent renames of existing IDs.
- [ ] Real native ingress/route exists and is reachable with NextGen enabled.
- [ ] Public SDK registration is available to a real plugin (not test-only).
- [ ] Cancellation semantics (if any) are applied before commit, never post.
- [ ] State mutation obeys revisions/epoch/generation ownership.
- [ ] Exception isolation and unload/reload cleanup are tested.
- [ ] Windows and Linux runtime evidence exists at the recorded gate; synthetic
      tests alone do not make an event implementation.
- [ ] Docs/examples updated; coverage CSV reflects the real label.

## 7. Evidence policy

Use only: `PLANNED`, `IMPLEMENTED`, `STATIC VERIFIED`, `BUILD VERIFIED`,
`RUNTIME VERIFIED`, `ACCEPTED`, `FAIL`, `BLOCKED`, `NOT RUN`. Runtime claims
require raw logs, commands, OS/environment, source SHA and counts. Static
validation never upgrades a runtime gate. Failures and skipped cases are
recorded, never hidden.

## 8. Current blockers

- Sem slot release not confirmed; SDK is static-only.
- Stage 4 runtime gates S4-01..S4-04 are NOT RUN / NOT ACCEPTED.
- Windows and Linux runtime evidence does not yet exist for the supported
  registration path.
