# SLForge NextGen — State Ownership

Status: **authoritative design rule for Stage 3** (static document; no
build/test executed). D-017 is implemented but not runtime-verified: with the
flag ON the host runs one managed pre-damage path (NextGen handlers, then the
production `legacy-compat` adapter invoking the legacy loop once); native
remains the sole HP/damage owner and emits `AfterDamage` exactly once after an
accepted commit; C# only dispatches that native-sourced event from the host
post ingress, which is gated on NextGen activation plus
`SLFORGE_PRIVATE_AFTER_DAMAGE=1`, and C# never commits. See
`docs/nextgen/DECISIONS.md` D-017, `STAGE3-PLAN.md`, and the differential
fixture contract in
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
| C# Greenfield host / NextGen runtime | Orchestration, ingress, callback dispatch, lifecycle | No | **No** | Yes — pre-phase, and (per D-017) post-commit dispatch from native ingress; never a commit or HP store |
| Rust `slforge-nextgen-runtime` | Deterministic reference/test mirror of the damage slice | No | No (fake worlds only) | **No — must never be** |

"Reference/test mirror" means it exists to be compared with the C# side by
fixtures and unit tests. It is not a library the host links, calls, or ships.

## 2. Who owns what

| Responsibility | Single owner | Notes |
|---|---|---|
| Current HP value, alive/dead flag | Native Rust game session | Never cached as authority in C#; a C# snapshot is read-only coaching data. |
| Applying damage (`min(amount, health)`, kill clamping, once) | Native session | The C# side must not call a mutating `IDamageWorld` from the bridge. |
| Revision and round-epoch authority | Native session | C# may pin/compare the values it was given; it must not invent or advance the authoritative revision. The per-victim accepted-commit revision counter reported as `victimRevision` is native-owned. |
| Compare-and-apply at commit | Native session | Native re-checks generation, alive, round, revision and amount against live state; a C# pre-check is advisory only. |
| `BeforeDamage` proposal/pre-phase | C# NextGen runtime (host bridge) | With ON, the bridge dispatches the NextGen pre-phase and then the production `legacy-compat` adapter runs the legacy loop once; the path produces a proposal and hands it to native. It does not commit. |
| Calling the native commit | Native session / the thin bridge call that requests it | One action, one authoritative apply. |
| `AfterDamage` emission | Native session, once, after a real accepted commit | Native issues the non-zero `damage_id` at admission and reports the committed applied amount, victim revision and killed flag after the health write lands. C# only dispatches that native-supplied event from the host post ingress (`NextGenAfterDamageDispatcher`), gated on NextGen activation and `SLFORGE_PRIVATE_AFTER_DAMAGE=1`; it never synthesizes `AfterDamage` from a proposal. The native post-event handler is a read-only subscriber and cannot alter or repeat the commit. |
| Damage handler subscription lifecycle in the host | C# NextGen runtime | Generation-safe owners; native owns its own state lifecycle. |
| Subscription lifecycle in the parity mirror | Test harness only | Present to prove C#/Rust parity of the pure pipeline; no host consumer. |
| Owner-thread admission | C# host/runtime boundary | The Rust mirror has no owner-thread guard by design (README D1); that is not a gap to close in the mirror. |
| Damage correlation ids | Native ingress at admission (D-017) | The non-zero `damage_id` is issued by native; C# uses it for dispatch and duplicate protection only. It is correlation metadata, not HP state. |

## 3. Why this rule exists

1. **No double application.** If C# also applied to an HP copy and native applied
   to session state, one action would deal damage twice and the two stores would
   diverge. Only native may apply.
2. **No lying post-phase.** A post event is only truthful after native commits.
   Native now emits exactly one read-only `AfterDamage` after an accepted
   commit (never for cancel, validation failure, failed apply or No-Op). C#
   dispatches only the native-supplied id and fields; it must never invent
   `AfterDamage` from a proposal or a mere return value.
3. **No split authority.** Two validators of record could disagree after an
   external actor changes revision/round between pre-phase and commit. Native is
   the final authority; C#'s decision is a proposal.
4. **No split or double pre-dispatch.** With the flag OFF the legacy path is
   unchanged. With it ON there is one managed pre-damage path: the NextGen
   pre-phase runs, then the production `legacy-compat` adapter invokes the
   legacy SDK loop exactly once with the proposal's amount and sticky
   cancellation (legacy subscribers are not silently skipped). Native applies
   the resulting proposal once. A plugin that deliberately registers both a
   NextGen handler and a legacy subscription receives two deliveries; that is
   visible in the handler inventory/diagnostics, never silent.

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
- no `AfterDamage` except one dispatched from the native post-commit ingress
  per D-017; C# must not synthesize it from a proposal, replay it, or emit it
  for a cancellation, validation failure, failed apply or No-Op outcome;
- no second legacy loop and no second native apply for one action; with ON the
  legacy loop runs once through the `legacy-compat` adapter, even when NextGen
  cancels, and zero NextGen handlers still reach legacy;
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

## 6. Current state of the repository (Stage 3, static; no build/test)

- **Production registration surface.** `ProposalOnlyBeforeDamageBridge` now
  exposes `Register` (NextGen handlers), `RegisterLegacyCompatibility`, and a
  handler inventory. `GameHost` creates the bridge only when
  `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` (default OFF) and registers the production
  `legacy-compat` row. If bridge/registry setup fails, activation fails closed:
  the NextGen path is not entered, `NextGenBeforeDamage` remains null, and the
  direct legacy path stays in charge with a diagnostic.
- **One managed pre-damage path with ON.** NextGen handlers run through the
  bridge; the lowest-priority `legacy-compat` adapter then runs the authentic
  legacy SDK loop exactly once with the resulting amount and sticky
  cancellation, and native applies the resulting proposal once. With the flag
  OFF the legacy path is unchanged. This replaces the Stage 2 "ON with zero
  NextGen handlers skips legacy" behavior per D-017; affected Stage 2 tests must
  be updated consciously.
- **Native post hook (landed, static).** The native session issues a non-zero
  `damage_id` at admission and, only for an accepted `Outcome::Damaged` or
  `Outcome::Death`, emits one read-only `sl_plugin_api::AfterDamage` after the
  health/hume write and the victim's accepted-commit revision are final. The
  event carries the native applied amount, victim revision, killed result and
  correlation id; cancel, validation failure, failed apply and No-Op emit
  nothing. The native wire probe forwards it as `AfterDamagePostV1` only when
  the post route was negotiated and requested.
- **Host post ingress (wired, static).** `GameHost` constructs
  `NextGenAfterDamageDispatcher` only when the NextGen pre path activated
  successfully and `SLFORGE_PRIVATE_AFTER_DAMAGE=1` was captured as an enabled
  route; otherwise the dispatcher is null and no `after_damage` callback is
  advertised to native. The host callback (`GameNotifications.AfterDamage`)
  forwards the native `AfterDamagePostV1` payload — native `damage_id`,
  victim/attacker identities, original/applied amounts, damage type, victim
  revision and killed flag — to the dispatcher. The dispatcher invokes the
  NextGen bus once with the native id, keeps a bounded duplicate-id guard,
  isolates handler faults and never commits or reads HP; handler faults cannot
  roll back or repeat the native commit.
- **Deployment defaults.** Both flags stay OFF
  (`SLFORGE_NEXTGEN_BEFORE_DAMAGE` and the private post route
  `SLFORGE_PRIVATE_AFTER_DAMAGE`). With NextGen ON, legacy subscribers are
  reached via the adapter, and the post callback is advertised only if
  activation succeeded and the post route flag is on. This is static evidence
  only; runtime activation and end-to-end behavior are not verified.
- **Static implementation landmarks (Stage 3).** Native emission:
  `crates/sl-game/src/session.rs:10393-10418`; native wire forwarding:
  `crates/slrusted/src/slforge/greenfield/before_damage_probe.rs:203-258` with
  startup gates in `startup.rs:274`, `371-380` and `608-611`; C# dispatcher
  construction and route capture: `Hosting/GameHost.cs:60-67`, `112`; callback
  advertisement: `Hosting/GetGameEvents.cs:86-88` and
  `Runtime/ManagedEventOwner.cs:61-62`; host ingress:
  `Events/Player/AfterDamageNotifications.cs:11-37`; dispatcher:
  `slforge/nextgen/SLForge.NextGen.Runtime/Hosting/NextGenAfterDamageDispatcher.cs:51-83`.
- The C# NextGen runtime still contains a self-contained **reference** damage
  pipeline whose `IDamageWorld` is exercised only through test fakes
  (`FakeDamageWorld`); the live bridge does not use that commit path. There is
  no C# HP store in the host.
- The Rust `slforge-nextgen-runtime` crate is a std-only reference implementation
  of the same damage slice; the host and bridge do not reference it. Its tests
  use in-memory fakes with a shared hook.
- The differential fixtures
  (`tools/slforge-nextgen/differential/fixtures/*.fixture`, 26 files in Stage 3)
  compare both reference pipelines under identical inputs. The Stage 3 set adds
  post-event fields, no-post cases, explicit revision/round pins and a
  generation-stale commit. They protect the *semantics* of the pre-phase, the
  envelope and the post contract; they do not exercise host wiring. Bridge
  behavior is covered by the C# host/bridge tests.

## 7. Remaining follow-ups for live bridge use

1. Obtain runtime evidence for the landed D-017 path (build/test window): one
   `AfterDamage` per accepted native commit with authoritative
   applied/revision/killed fields and the native `damage_id`; none on cancel,
   validation failure, failed apply or No-Op; the host route is advertised and
   dispatches only when NextGen activation and
   `SLFORGE_PRIVATE_AFTER_DAMAGE=1` are both on. Until then this document is a
   static design record, not runtime verification.
2. Wire the production NextGen plugin host so plugin handlers can register
   through the bridge's `Register` at startup and appear in the inventory; keep
   the flags opt-in until runtime/end-to-end proof exists.
3. Prove single-flight end to end with at least one registered handler and the
   native apply: one NextGen pre-dispatch, one legacy loop, one native commit,
   and one post dispatch per accepted action; zero NextGen handlers still reach
   legacy; a NextGen cancel still reaches legacy subscribers once with sticky
   cancellation and emits no post; OFF is unchanged. Current C# bridge tests
   cover proposal propagation, failure mapping, handler inventory and activation
   fallback.
4. Re-run the C#↔Rust differential suite when a test window opens (26 fixtures)
   and after any change to the damage slice; keep fixtures language-neutral and
   report mismatches instead of forking expectations. Re-run the static fixture
   lint (`tools/slforge-nextgen/differential/lint_fixtures.py`) after editing
   the fixture set.

## 8. References

- Stage 3 plan and decisions: `docs/nextgen/STAGE3-PLAN.md`,
  `docs/nextgen/DECISIONS.md` D-017 (safe activation, legacy compatibility and
  additive native `AfterDamage`).
- Stage 2 invariants (historical): `docs/nextgen/STAGE2-PLAN.md` §"Hard invariants".
- Damage slice and lifecycle: `docs/nextgen/ARCHITECTURE.md`.
- Parity boundary and fixture format:
  [`tools/slforge-nextgen/differential/README.md`](../../tools/slforge-nextgen/differential/README.md).
- Rust mirror: `crates/slforge-nextgen-runtime/`.
