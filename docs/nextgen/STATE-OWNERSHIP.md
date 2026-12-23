# SLForge NextGen — State Ownership

Status: **authoritative design rule for Stage 2** (static document; the C# host
bridge is opt-in and proposal-only, and native remains the sole HP owner). See
`STAGE2-PLAN.md` §"Hard invariants" and the differential fixture contract in
[`tools/slforge-nextgen/differential/README.md`](../../tools/slforge-nextgen/differential/README.md).

## 1. The rule

> **The native Rust game session is the sole owner of entity HP and the sole
> applicator of damage.** The C# Greenfield host layer orchestrates. The Rust
> `slforge-nextgen-runtime` crate is a **reference/test mirror** and must never
> be wired into the host as a live HP store, a second validator of record, or a
> second dispatcher.

Read those three roles as separate, non-interchangeable things:

| Actor | Role | Owns HP? | May mutate HP? | Wired into the live host? |
|---|---|---|---|---|
| Native Rust game session | Authoritative game state | **Yes — sole owner** | **Yes — exactly once per accepted action** | Yes (existing game) |
| C# Greenfield host / NextGen runtime | Orchestration, ingress, callback dispatch, lifecycle | No | **No** | Yes — but only the proposal/pre-phase is in Stage 2 |
| Rust `slforge-nextgen-runtime` | Deterministic reference/test mirror of the damage slice | No | No (fake worlds only) | **No — must never be** |

"Reference/test mirror" means it exists to be compared with the C# side by
fixtures and unit tests. It is not a library the host links, calls, or ships.

## 2. Who owns what

| Responsibility | Single owner | Notes |
|---|---|---|
| Current HP value, alive/dead flag | Native Rust game session | Never cached as authority in C#; a C# snapshot is read-only coaching data. |
| Applying damage (`min(amount, health)`, kill clamping, once) | Native session | The C# side must not call a mutating `IDamageWorld` from the bridge. |
| Revision and round-epoch authority | Native session | C# may pin/compare the values it was given; it must not invent or advance the authoritative revision. |
| Compare-and-apply at commit | Native session | Native re-checks generation, alive, round, revision and amount against live state; a C# pre-check is advisory only. |
| `BeforeDamage` proposal/pre-phase | C# NextGen runtime (host bridge) | This is the only phase the Stage 2 bridge may expose. It produces a proposal and hands it to native; it does not commit. |
| Calling the native commit | Native session / the thin bridge call that requests it | One action, one authoritative apply. |
| `AfterDamage` emission | Native session, once, after a real commit | **The native post hook does not exist yet.** The C# bridge must not fabricate `AfterDamage` from a proposal or a mere return value. |
| Damage handler subscription lifecycle in the host | C# NextGen runtime | Generation-safe owners; native owns its own state lifecycle. |
| Subscription lifecycle in the parity mirror | Test harness only | Present to prove C#/Rust parity of the pure pipeline; no host consumer. |
| Owner-thread admission | C# host/runtime boundary | The Rust mirror has no owner-thread guard by design (README D1); that is not a gap to close in the mirror. |
| Damage correlation ids | The dispatching layer that admits the action | Generated ids are correlation metadata, not HP state. |

## 3. Why this rule exists

1. **No double application.** If C# also applied to an HP copy and native applied
   to session state, one action would deal damage twice and the two stores would
   diverge. Only native may apply.
2. **No lying post-phase.** Native has no post-commit callback yet. Emitting
   `AfterDamage` after only returning a proposal would report a commit that may
   never happen (or may be rejected by native). Until a real native post hook
   exists, only the pre/proposal phase is bridged.
3. **No split authority.** Two validators of record could disagree after an
   external actor changes revision/round between pre-phase and commit. Native is
   the final authority; C#'s decision is a proposal.
4. **No double dispatch.** An action admitted with the NextGen bridge on runs
   through exactly one pre-dispatch path (NextGen or legacy, never both). With
   the bridge off, the legacy path is unchanged.

## 4. What "not wired into the host" forbids

These are review blockers, not stylistic preferences:

- no host/plugin/NextGen project references the `slforge-nextgen-runtime` crate
  or calls its `DamagePipeline`, `EventBus`, `DamageWorld` implementations;
- no production `DamageWorld` implementation is registered in C#; C#'s
  `FakeDamageWorld` is test-only, and the bridge must not call a mutating
  `IDamageWorld`;
- no host cache, DTO, database row or Greenfield entity copy is treated as the
  source of truth for HP or alive state;
- no C# commit, fallback commit, optimistic local HP write, or "apply if native
  is unavailable" path;
- no synthetic `AfterDamage` from the bridge before a native post-commit hook
  exists;
- no second pre-dispatch for the same action;
- no edits that make the mirror's parity fixtures depend on native patches to
  pass — fixture divergence is a review finding, not a reason to fork expected
  values.

The parity tests are the one legitimate place where the C# side runs its own
pipeline against a fake world: that is a test double and a reference comparison,
not host state. See `tools/slforge-nextgen/differential/README.md` §2.

## 5. Threading and lifecycle consequences

- **Live path:** the authoritative apply executes in/through the native session
  boundary. C# callbacks run in the host's owner-thread model; C# never mutates
  native HP from any thread. A snapshot C# holds for orchestration is stale by
  construction and must be treated as advisory.
- **Lifecycle:** unloading a C# plugin generation stops its host callbacks; it
  cannot and must not reset native HP. Native owns entity lifetime (death,
  respawn, round) and reports it. Re-activating a generation must not resurrect
  the mirror's old subscriptions in the host.
- **Owner thread:** C# rejects work on the wrong thread with
  `OwnerThreadViolation`. The Rust mirror has no thread identity and no
  owner-thread guard; the differential fixtures deliberately do not model this
  (D1). This is a documented boundary, not an unfixed parity gap.
- **Reentrancy:** the Rust mirror handlers never receive the bus, so it cannot
  re-enter dispatch; `postDispatchTruncated` is always `false` there (D2). The
  C# depth ceiling is a live-host concern and stays tested on the C# side.

## 6. Current state of the repository (Stage 2)

- **Opt-in proposal-only bridge exists.** `GameHost` creates
  `ProposalOnlyBeforeDamageBridge` only when
  `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` (default OFF). It dispatches the NextGen
  `BeforeDamage` pre-phase on its `EventBus` and returns a
  `BeforeDamageProposalResult` to the native ingress. The bridge never reads a
  health store, never calls an `IDamageWorld`, never commits, and never emits
  `AfterDamage`. No production code registers handlers on its bus yet; only
  tests and the future NextGen plugin host subscribe.
- **One managed pre-dispatch path.** With the flag ON, the bridge is the only
  managed pre-damage path (the legacy SDK subscriber loop is skipped); native
  applies the resulting proposal once. With the flag OFF, the legacy path is
  unchanged. With zero registered handlers the seed proposal passes through
  unchanged.
- **Deployment warning.** Do not enable the flag in production until the
  NextGen handler host is wired: with zero handlers, legacy pre-damage
  subscribers would silently stop receiving events.
- The C# NextGen runtime still contains a self-contained **reference** damage
  pipeline whose `IDamageWorld` is exercised only through test fakes
  (`FakeDamageWorld`); the live bridge does not use that commit path. There is
  no C# HP store in the host.
- The Rust `slforge-nextgen-runtime` crate is a std-only reference implementation
  of the same damage slice; the host and bridge do not reference it. Its tests
  use in-memory fakes with a shared hook.
- The differential fixtures
  (`tools/slforge-nextgen/differential/fixtures/*.fixture`) compare both
  reference pipelines under identical inputs. They protect the *semantics* of
  the pre-phase and envelope; they do not exercise host wiring. Bridge behavior
  is covered by the C# `HostBridgeTests` and `BeforeDamageBridgeTests`.

## 7. Remaining follow-ups for live bridge use

1. Add a real native post-commit hook and an ABI to deliver it; until then the
   bridge stays proposal-only and must not emit `AfterDamage` (D-011, Stage 2
   plan).
2. Wire the NextGen plugin host so production handlers can register on the
   bridge bus, then decide whether the flag can default on. Keep it opt-in until
   then (see the deployment warning in §6).
3. Prove single-flight end to end with at least one registered handler and the
   native apply: one pre-dispatch and one apply per accepted action with the flag
   on, no legacy dispatch, and an unchanged legacy path with it off. Current C#
   bridge tests cover proposal propagation, failure mapping and zero-handler
   passthrough.
4. Re-run the C#↔Rust differential suite when a test window opens, and after any
   change to the damage slice; keep fixtures language-neutral and report
   mismatches instead of forking expectations.

## 8. References

- Stage 2 invariants: `docs/nextgen/STAGE2-PLAN.md` §"Hard invariants".
- Damage slice and lifecycle: `docs/nextgen/ARCHITECTURE.md`.
- Parity boundary and fixture format:
  [`tools/slforge-nextgen/differential/README.md`](../../tools/slforge-nextgen/differential/README.md).
- Rust mirror: `crates/slforge-nextgen-runtime/`.
