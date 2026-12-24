# SLForge NextGen — Architecture (increment 0)

This document describes the intended design of the vertical-slice foundation and the invariants that the independent review checks. Implementation lives under `slforge/nextgen`; the existing Rust Core, Greenfield Host, owner-thread admission and CoreCLR loader are intentionally untouched.

## 1. Layers

```
┌────────────────────────────────────────────────────────────────────┐
│ Contract source: slforge/nextgen/contracts/events.v3.json          │
│ 682 target IDs + allocated EventKinds 1..78 + aliases             │
└───────────────┬────────────────────────────────────────────────────┘
                │ deterministic generation
       ┌────────┴─────────┐
       ▼                  ▼
C# Contracts        Rust contracts crate
(EventKind, args,   (EventKind, args,
 descriptors)        descriptors)
       │                  │
       ▼                  ▼
C# NextGen Runtime   Rust NextGen runtime
(events, revisions,  (parity mirror of the
 results, lifecycle,  damage decision pipeline)
 scheduler)               │
       │                  │
       └──── host/game integration (NEXT increment) ─────┐
                                                        ▼
                  existing Greenfield Host / Rust Core / CoreCLR
```

Nothing in this increment replaces the existing host. The game-to-pipeline bridge is deliberately a separate follow-up because the PB2 worktree must not be disturbed and no build window exists. The runtime is written so that the bridge receives a typed action (entity, amount, damage kind, revision, round) and returns a typed result.

## 2. Single source of truth

`events.v3.json` is the only hand-edited contract. It is seeded from the Phase 3 682-event target catalog and from the existing 77 SLForge kinds. Every record carries a target ID, canonical public name, provisional aliases, domain/phase, cancellability, payload type, allocation state and provenance. Existing IDs are append-only. Catalog-only events have `eventKind: null` and are not exposed as executable types in this increment. `BeforeDamage` keeps EventKind 5; the post counterpart `AfterDamage` is allocated 78. Names beyond the implemented slice remain tentative per Phase 3.

## 3. Damage vertical slice

```
game action (victim, attacker, base amount, kind, revision, round)
   │
   ├─ 1. owner-thread admission (reject non-owner thread with typed error)
   ├─ 2. precondition: generation active, victim alive/current, expected revision
   ├─ 3. BeforeDamage dispatch (pre, mutable private proposal)
   │       handlers sorted: priority desc → generation/plugin ordinal → sequence
   │       each handler gets a staged copy; exception ⇒ rollback its stage only
   │       IsAllowed=false is sticky; IsCancelled is read-only view
   ├─ 4. Validate staged proposal: amount finite, non-negative, bounded;
   │       victim still alive; revision still expected; veto ⇒ no commit
   ├─ 5. Commit atomically: revision bump + world change (compare-and-swap);
   │       failure ⇒ typed result, no state change
   ├─ 6. AfterDamage dispatch (post, immutable snapshot; no veto, no mutation)
   └─ 7. return typed OperationResult<DamageOutcome> (applied/cancelled/stale/...)
```

A cancelled or rejected action never produces `AfterDamage` and never changes world state or revision. Handler exceptions are isolated and reported; they do not escape into the game loop. The post callback receives values captured at commit time, including the final amount and the new revision.

## 4. Ordered handlers

Global cross-plugin ordering is opt-in per event (ADR-015). The damage events opt in explicitly, so for them ordering is a property of the dispatcher, not of registration timing: priority descending, then a deterministic plugin/generation key, then subscription sequence. Two plugins with equal priority execute in the same order regardless of load order. Re-subscribing within a generation gets a new sequence. Events that do not opt in keep per-plugin ordering and must not assume cross-plugin determinism. The existing SDK's per-plugin priority semantics are not changed.

## 5. Results, revisions and cancellation

- `OperationResult<T>` distinguishes success from typed failures; a failure never carries a fake success payload.
- Revisions are monotonically increasing per entity incarnation. Preconditions are explicit (`exact` expected revision or none).
- The commit is compare-and-swap. `Applied` means the world changed exactly once. `Cancelled` means a veto was accepted. `Stale`/`RevisionMismatch` means the target incarnation or version is no longer valid.
- Commands carry a command ID and are deduplicated per generation and current round; replaying an accepted command must not apply the damage twice. A round advance clears the command cache, so the same ID may execute in the new round.

## 6. Generation ownership and cleanup

A plugin generation owns its subscriptions, timers and deferred work. Revocation is driven by the generation, not by cooperative plugin disposal:

- a subscription acquires a dispatch lease before each handler; after unload no new lease is granted;
- an in-flight handler call may finish, but no further handler from that generation runs;
- unsubscribe/dispose is idempotent and removes the registration;
- timers and deferred tasks capture generation ID, round epoch and (where relevant) entity token; any mismatch yields typed expiry/cancellation, not execution;
- closing/disabling a generation drains or detaches its registrations so that no registry entry remains.

The owner-thread guard enforces the admission rule at the runtime boundary. The scheduler is deterministic and driven by an injectable game clock, not wall-clock sleeps.

## 7. Round epoch

A `RoundEpoch` identifies the current round/session. Deferred work explicitly opts into global scope if it must survive a round boundary. Everything else is invalidated at round end; a callback created in round N must not execute in round N+1. Round changes are lifecycle events and also invalidate timers bound to the old epoch.

## 8. Trusted in-process model (explicit limitation)

SLForge plugins are trusted .NET assemblies loaded into the host's CoreCLR process and scheduled on the owner thread. The following are reliability invariants, not a security boundary:

- readonly snapshots prevent accidental mutation and preserve event ordering guarantees;
- exception isolation limits blast radius of buggy handlers but does not prevent a handler from calling arbitrary .NET APIs, blocking the owner thread, exhausting memory, or mutating shared static state;
- generation unload removes registrations, but it cannot revoke capabilities already granted to running in-process code.

Real adversarial isolation would require a process boundary or a stricter ALC/ABI design. It is out of scope for this increment and must be stated in developer-facing docs.

## 9. Integration boundary (follow-up)

The existing host keeps its own owner-thread admission, generation-safe handles and event ingress. The follow-up bridge must adapt existing ingress calls to this pipeline without duplicating admission or changing lifecycle ownership. That bridge requires a build/test window and is tracked in `TASK-BACKLOG.md`; it is not claimed here.
