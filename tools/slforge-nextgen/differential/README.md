# SLForge NextGen — Language-neutral differential fixtures

Status: static artifacts only. **No builds or tests have been run** in the Stage 2
or Stage 3 windows; everything here is verified by inspection. The Stage 3
extensions (post-event capture, generation-unload hook, additional no-post
fixtures) are additive: every Stage 2 fixture and canonical field is unchanged.

This directory is the single source of truth for C#/Rust damage-pipeline parity.
Each fixture is one self-contained scenario with the same inputs and the same
**canonical observable expectations** for both runtimes. The Rust runner is
`crates/slforge-nextgen-runtime/tests/differential.rs`; the C# counterpart is
owned by `testing-dx` (planned at
`slforge/nextgen/SLForge.NextGen.Tests/Differential/DifferentialFixtureTests.cs`).
The fixtures are the contract between them: do not fork expected values per
language.

The ownership boundary this parity protects is documented in
[`docs/nextgen/STATE-OWNERSHIP.md`](../../../docs/nextgen/STATE-OWNERSHIP.md):
the native Rust game session is the only live HP owner, the C# NextGen runtime
only orchestrates, and the Rust `slforge-nextgen-runtime` crate is a reference /
test mirror that must never be wired into the host as a second HP store.

## 1. Canonical comparison

A language-neutral comparison asserts only the fields below. Both implementations
compare their own native result objects, mapped to these names:

- `status`, `errorCode`, `isSuccess`
- `damageId`, `damageType`, `originalAmount`, `appliedAmount`, `killed`,
  `committed`, `wasCancelled`, `cancelReason`, `expectedRevision`, `revision`,
  `roundEpoch`, `postDispatchTruncated`
- error details as an exact key/value map (`errorDetail.*`)
- the immutable post-event snapshot taken by a fixture `capture` handler:
  `post.count`, `post.damageId`, `post.victim`, `post.attacker`,
  `post.originalAmount`, `post.appliedAmount`, `post.damageType`,
  `post.victimRevision`, `post.killed` (Stage 3; see §3)
- before/after handler invocation traces:
  `kind | pluginId | generation | priority | sequence | handlerName | outcome`
- fault trace identities: `kind | pluginId | generation | priority | sequence | handlerName`
- final world state and call counters (`world.*`)

Not canonical, by design:

- error/handler **messages and exception/panic text** (language-specific);
- exception types;
- enum numeric values (the harness maps fixture tokens such as `Applied`,
  `Stale`, `before` to its own enum values);
- validation message strings.

A fixture may omit an expected field; that field is then not asserted. Omitted
fields are used only for the two long-Unicode `damageType` scenarios (see §7)
and for world fields that do not exist when the victim is missing.

Enum tokens use the C# member names, which the Rust mirror shares:
`Applied`, `Rejected`, `Cancelled`, `Stale`, `RevisionMismatch`, `NotFound`,
`Expired`, `ValidationFailed`, `CallbackDepthExceeded`;
`None` is never used as an error token on a failure; a successful expected block
omits `errorCode` (see §4). Rust `ErrorCode` and `OperationStatus` contain every
token used here. Handler
outcomes are `Completed`, `Cancelled`, `Faulted`. Kinds are `before`, `after`.
`generation`/`sequence`/`priority` are decimal integers; amounts are invariant
decimal numbers compared as `f64`/`double` (use `InvariantCulture` in C#).

## 2. Fake world shared contract

Both test harnesses use one standard fake world with identical semantics. It is
the same contract as the existing C# `FakeDamageWorld` plus the documented hook.

State: exactly one entity slot. Fields: `exists`, victim id, generation,
revision, health, alive, round epoch. The fixture's `[request].victim` is the id
the pipeline asks for; when `[world].exists = false` the world has no entity.

- `Read(id)`: increments `world.readCalls`; returns a snapshot of the victim
  (id, generation, revision, health, alive, roundEpoch) or nothing when
  `exists = false` or the id differs.
- `TryApplyDamage(commit)`: increments `world.applyCalls`; first runs the
  optional `[hook] beforeApply` mutation, then checks in this order:
  exists → generation → expected round (only when the commit carries one) →
  alive → expected revision → amount finite/non-negative. On failure it returns
  a typed failure and changes nothing; on success it applies
  `applied = min(amount, health)`, `health -= applied`, `alive = health > 0`,
  `revision = revision.Next()`, and returns `(revision, killed = !alive, applied)`.
  It increments `world.committedCount` only for a successful apply result.
- World-level failure codes: missing → `NotFound`/`EntityNotFound`; generation →
  `Stale`/`StaleEntity`; round → `Stale`/`Expired`; dead → `Rejected`/`Rejected`;
  revision → `RevisionMismatch`/`RevisionMismatch` with `expectedRevision` and
  `actualRevision` details; invalid amount → `ValidationFailed`/`ValidationFailed`.
  These two codes are the only world-level details; the pipeline adds `damageId`
  to every failure.
- `world.committedCount` counts successful apply results (0 or 1 for one action).
  It is derived by the test harness, not by the fixture format.

`[hook] beforeApply` is one of:

- `none` (default)
- `bumpRevision`: victim revision + 1 before the world checks (external actor)
- `advanceRound`: victim round epoch + 1
- `advanceGeneration`: victim generation + 1 — models the entity slot being
  unloaded and reused between validation and commit (Stage 3); the commit check
  then fails `Stale`/`StaleEntity`
- `killVictim`: victim alive = false

The hook mutates the **same shared world** the pipeline reads. C# implements this
with `FakeDamageWorld.BeforeApply`; Rust uses a shared `Arc<Mutex<...>>` world.
The hook does not change the counters above.

## 3. Fixture grammar

One scenario per file, `fixtures/<scenario-id>.fixture`, UTF-8, LF. Lines are
`key = value`; surrounding whitespace on key/value is trimmed. Blank lines and
lines starting with `#` are ignored. Section headers are `[name]`. Values are
unquoted and may contain spaces; they may be empty. `-` means "no value" in
trace and `cancelReason` fields. The grammar is deliberately line-oriented so
both sides can parse it with the standard library only (Rust has no serde).

Sections and keys:

```text
[scenario]
id = <scenario id>              # must equal the file stem
description = <one line>

[world]
exists = true|false             # default true
victim = <u64>
generation = <u64>
revision = <u64>
health = <number>
alive = true|false
roundEpoch = <u64>

[request]
damageId = <string>             # omit or leave empty -> generated ("dmg-00000001")
attacker = <u64>
victim = <u64>
generation = <u64>
amount = <number>
damageType = <string>           # omit -> "generic"
expectedRevision = <u64>        # optional; omit -> pin at admission
expectedRoundEpoch = <u64>      # optional; omit -> pin at admission

[hook]                          # optional
beforeApply = none|bumpRevision|advanceRound|advanceGeneration|killVictim   # default none

[revocations]                   # optional; applied after subscribe, before dispatch
revokeSubscription = <handler index>   # 1-based index from [handlers]
deactivateOwner = <pluginId>:<generation>

[handlers]                      # 0..n entries; key is the 1-based subscription index
<index> = before|after | <pluginId> | <generation> | <priority> | <handlerName> | <actions>
```

Details:

- Handler subscription sequence equals `[handlers]` order (`1..n`). Entries may
  be written in any priority order; execution order is the bus total order
  (priority desc, plugin id ordinal asc, generation asc, sequence asc), so a
  fixture can list handlers in registration order and expect them reordered.
- `handlerName` empty means the invocation/fault has no name (`null`). In
  expected traces `-` means the same.
- `<actions>` is `none` or `;`-separated operations executed in listed order:
  - `setAmount:<number>` — `args.set_amount(n)` / C# `args.Amount = n`
  - `setType:<text>` — `args.set_damage_type(text)` / C# `args.DamageType = text`
  - `cancel` — cancel with no reason
  - `cancel:<text>` — cancel with that reason (text may be empty)
  - `allow` — `set_allowed(true)`; never un-cancels
  - `deny` — `set_allowed(false)`; equivalent to `cancel` with no reason
  - `panic` — throw/panic after any previous operations (kept last)
  - `advanceRound`, `bumpRevision`, `advanceGeneration`, `killVictim` — mutate
    the shared fake world; these are admitted on `before` handlers only and are
    how a fixture models another actor between admission and validation.
  - `capture` — `after` handlers only (Stage 3): snapshot the immutable
    `AfterDamageArgs` the handler received into the post-event observables (§4).
    It is an ordinary handler action, so the subscription still appears in the
    `after.*` trace. It may be combined with `panic`.
- `after` handlers accept only `none`, `capture` and `panic`; after args are
  immutable in both languages. Any other post action is invalid.
- `post.count` counts how many times `capture` ran in the whole fixture run. The
  other post fields come from the **last** snapshot. A cancel, admission
  rejection, validation failure, failed commit or panic before the post phase
  means `capture` never runs and `post.count = 0`.
- Handler subscriptions are created with the fixture's owner `(pluginId,
  generation)` and priority; the generated C#/Rust subscription id is recorded
  by the harness (it is not a canonical field).

## 4. Expected block

```text
[expected]
status = <OperationStatus token>
errorCode = <ErrorCode token>     # required on failure; omit on success
isSuccess = true|false
damageId = <string>
damageType = <string>             # optional, see §1
originalAmount = <number>
appliedAmount = <number>
killed = true|false
committed = true|false
wasCancelled = true|false
cancelReason = <string>|-        # - means null
expectedRevision = <u64>
revision = <u64>
roundEpoch = <u64>
postDispatchTruncated = true|false
errorDetail.<key> = <value>       # failure outcomes only; EXACT map
before.<n> = before|alpha|1|100|1|boost|Completed
after.<n> = after|alpha|1|100|2|observe|Completed
fault.<n> = before|alpha|1|100|1|faults
world.exists = true|false
world.health = <number>
world.revision = <u64>
world.alive = true|false
world.roundEpoch = <u64>
world.generation = <u64>
world.readCalls = <u64>
world.applyCalls = <u64>
world.committedCount = <u64>
post.count = <u64>                 # Stage 3; see below
post.damageId = <string>
post.victim = <u64>
post.attacker = <u64>
post.originalAmount = <number>
post.appliedAmount = <number>
post.damageType = <string>
post.victimRevision = <u64>
post.killed = true|false
```

- For a failure, the error detail map is compared **exactly** with all
  `errorDetail.*` entries; absent keys mean "must not be present". Success
  fixtures have no `errorDetail.*` entries.
- `before.<n>` / `after.<n>` / `fault.<n>` lines are compared as ordered arrays
  of their 1-based numeric suffix; no entries means an empty array. The value
  fields are `kind | pluginId | generation | priority | sequence | handlerName |
  outcome` for invocations and `kind | pluginId | generation | priority |
  sequence | handlerName` for faults. The `kind` token must agree with the array
  (`before` array / `after` array); the harness may ignore the repeated kind.
- `world.exists = false`: omit health/revision/alive/roundEpoch/generation;
  `world.readCalls`, `world.applyCalls`, `world.committedCount` still apply.
- `isSuccess` maps to C# `OperationOutcome.IsSuccess` and to Rust
  `OperationOutcome::is_success`; both are defined as "the error is null". The
  pipeline only produces a success outcome with status `Applied`, so this is
  equivalent to `status == Applied` for every outcome it returns. Stage 3
  aligned the Rust predicate definition itself (D5, now closed).
- `post.*` (Stage 3): only the keys present are asserted; a fixture with no
  `post.*` keys asserts nothing about post events. A fixture may not assert any
  other `post.*` field without `post.count` — it is the required anchor. A
  no-post fixture must say `post.count = 0` and nothing else; the C# runner
  rejects an unanchored post block. With captures, the other post keys are the
  values from the **last** `capture` invocation. `post.originalAmount`
  is `AfterDamageArgs`' original amount (the request amount, before any
  pre-handler edit); `post.appliedAmount` is the committed applied amount;
  `post.victimRevision` is the revision returned by the successful commit (or,
  for a killing clamp, the same new revision); `post.killed` is the commit's
  kill flag. No fixture may assert `post.*` fields other than `post.count`
  without at least one `capture` handler.
- If a fixture uses a `capture` handler after a committed action, the trace
  `after.<n>` entry for that subscription is still expected; a fixture proving
  "no post" simply has no `after.<n>` entries.

## 5. Rust runner

`cargo test -p slforge-nextgen-runtime --test differential` (NOT RUN; builds are
forbidden in this window) reads every `*.fixture` in `fixtures/`, builds a fresh
pipeline + shared fake world, subscribes handlers in listing order, applies the
revocations, invokes `apply_damage`, and asserts the canonical expectations.
The runner is std-only and has no external dependencies, matching the crate's
constraint. The runtime `src/` changes that close the gaps in §6 are limited to
`result.rs`, `revision.rs` and `pipeline.rs`; `Cargo.toml` gains no
dependencies, and the fixture runner is std-only.

A stdlib-only static lint, `python tools/slforge-nextgen/differential/lint_fixtures.py`,
validates the fixture grammar, the `post.count` anchor rules, and that the
on-disk inventory matches `EXPECTED_FIXTURES`; it runs no Rust or C# code.

Stage 3 extends the same runner with: the `capture` after action and `post.*`
observables (per-fixture `Arc<Mutex<PostCapture>>`); the `advanceGeneration`
hook and before action; the `[hook]`/after-action validation for the new tokens;
the seven additional fixtures listed in §7 (26 total, guarded by the
`EXPECTED_FIXTURES` array); and the standalone D5 predicate guard test.

## 6. Gap matrix (Stage 2 task-9, updated for Stage 3 task-15)

Closed on the Rust side (Stage 2, unless noted):

| # | Gap | Rust change |
|---|---|---|
| R1 | Pre-dispatch depth ceiling returned `Rejected`; C# returns `OperationStatus.CallbackDepthExceeded` | Added `OperationStatus::CallbackDepthExceeded`; depth branch now uses it. Structural in Rust; the C# reentrancy tests are the only live path. |
| R2 | `damageType` length counted Unicode scalar values; C# `string.Length` counts UTF-16 code units | Validator counts `encode_utf16().count()`. |
| R3 | Cancellation error omitted `cancelReason` when the reason was absent; C# always includes it (empty string) | Always attach `cancelReason`, empty when none. |
| R4 | Immediate admission `EntityNotFound` lacked the `victim` detail; C# includes it | Added `victim` detail. |
| R5 | `RevisionPrecondition::check` mismatch error lacked `expectedRevision`/`actualRevision` details; C# includes them | Added both details. |
| R6 (Stage 3) | C# `IsSuccess` is `Error is null`; Rust `OperationOutcome::is_success` tested the status token and `OperationResult` had no such predicate | Both Rust predicates now test `error.is_none()`; `OperationResult::is_success` added. Standalone test `success_predicate_matches_csharp_error_is_null_rule` guards it. |

Documented divergences that are **not** closed (rationale in each row):

| # | Divergence | Rationale / handling |
|---|---|---|
| D1 | Rust has no owner-thread guard; C# checks the owner thread first (`OwnerThreadViolation`) | By design: the Rust crate is a single-threaded reference mirror and has no host thread identity. Owner-thread admission is a C# host/bridge concern; covered by C# `OwnerThreadTests`, excluded from fixtures. |
| D2 | C# can re-enter dispatch (handlers receive the bus) and hit the depth ceiling / `PostDispatchTruncated`; Rust handlers never receive the bus | Structural: no reentrant path exists in the mirror. `CallbackDepthExceeded` status and `postDispatchTruncated` are present for outcome-shape parity; Rust always reports `false`. Reentrancy/post-depth stay C#-only tests. |
| D3 | C# `ErrorCode` has extra members not reachable from the damage pipeline (`InvalidCommand`, `MissingRevision`, `Unsupported`, `AlreadyProcessed`, `EntityMismatch`, `GenerationMismatch`, `RoundMismatch`, `HandlerFault`, `Disposed`, `RevisionOverflow`); Rust keeps the damage-slice subset. `OperationStatus` also has `Unsupported`/`Duplicate` on the C# side only | Out of the parity scope: the fixture matrix only uses codes the pipeline can produce. Adding unused members would imply coverage that does not exist. |
| D4 | C# `Revision` is `long` with an overflow failure; Rust `Revision` is `u64` and saturates | Fixture domain stays well below the ceiling. Revision exhaustion is outside the damage slice; no live host consumes the mirror. |
| D6 | C# `EventFault` carries an exception; Rust carries a panic message | Messages/exception types are excluded from canonical comparison; only handler identity and fault presence are compared. |
| D7 | C# error messages, validation messages and default texts differ in wording | Not canonical; comparison uses codes, status, and details only. |
| D8 | Subscriptions can be revoked *during* C# dispatch (a handler disposes another subscription); not modeled here | The fixtures apply `[revocations]` before dispatch. Lifecycle during dispatch is covered by the C# lifecycle tests and the Rust bus's snapshot semantics; not part of this fixture set. |
| D9 | The C# host bridge is opt-in, never commits and never holds HP. On disk (unbuilt) the ON path registers the production `legacy-compat` adapter and exposes a handler inventory; a `NextGenAfterDamageDispatcher` and additive `AfterDamagePostV1` wire shape exist. D-017 authorizes the native post-commit `AfterDamage` notification; the native emission hook and host post-ingress wiring are owned by `event-runtime` (task-14) and were still pending at this writing | Ownership is documented in `docs/nextgen/STATE-OWNERSHIP.md`; the fixtures cover the pure reference pipelines, not host wiring. The Stage 3 fixtures define the reference contract the native hook must satisfy (authoritative post snapshot after a real commit, none on cancel/failure). Bridge behavior is covered by C# `HostBridgeTests` and `BeforeDamageBridgeTests`. |

### Stage 3 disposition of the seven remaining behavioral partials

The seven behavioral partials for this workstream are D1, D2, D4, D5, D6, D7 and
D8. D3 (API surface) and D9 (host boundary) are not behavioral divergences of the
damage slice; they are listed for completeness. Disposition after Stage 3:

| Gap | Disposition | Basis |
|---|---|---|
| D1 | **Justified — excluded boundary** | Owner-thread admission requires a live C# host thread identity; the Rust crate is a single-threaded reference mirror and intentionally has no guard. C# `OwnerThreadTests` own it; no fixture pretends to cover it. |
| D2 | **Justified — unreachable in mirror** | Rust handler signatures receive no bus, so re-entrancy, callback-depth exhaustion and `PostDispatchTruncated` cannot arise. Status/depth fields remain shape-compatible; `postDispatchTruncated` is always false in Rust. C# event tests own this. |
| D4 | **Justified — outside fixture domain** | C# `Revision` is `long` and throws at the ceiling; Rust is `u64` and saturates. No fixture goes near the ceiling, and no live host consumes the mirror. Documented as a limit, not claimed as parity. |
| D5 | **Closed (Stage 3)** | R6: both Rust success predicates now define success as `error.is_none()`, matching C#; guarded by a standalone unit test. |
| D6 | **Justified — non-canonical** | Fault messages/exception types are language-specific and never compared; identity and presence are canonical and covered by traces. |
| D7 | **Justified — non-canonical** | Error/validation wording differs and is excluded from the canonical field set (§1); codes and details are compared. |
| D8 | **Justified — unreachable in mirror** | Rust handlers cannot revoke subscriptions during dispatch; `[revocations]` apply before dispatch. Dispatch-time revocation is covered by C# lifecycle tests and the Rust bus's snapshot tests. |
| D3 | **Justified — API surface only** | Extra C# enum members belong to the command/idempotency layer; adding unused Rust members would imply coverage that does not exist. |
| D9 | **Boundary owned by task-14 (native hook pending at this writing); reference contract covered here** | C# host wiring and native commit remain outside the differential matrix. Stage 3 fixtures assert the post-event semantics the D-017 native hook must satisfy. |

Seven-partial summary: **1 closed (D5) and 6 explicitly justified** (D1, D2, D4,
D6, D7, D8), with D3 and D9 documented as outside the behavioral set.

## 7. Scenario catalog

All use the base world (victim 7, generation 2, revision 3, health 100, alive,
round 5) and base request (attacker 1, victim 7, generation 2) unless noted.

| Fixture | Covers |
|---|---|
| `applied-basic` | basic commit, generated `damageId` (`dmg-00000001`), counters |
| `pre-adjust-post-observe` | pre-handler adjusts amount/type; post runs once; global sequence |
| `pre-cancel-sticky` | veto sticky; first reason wins; handlers after veto still run; no post |
| `pre-panic-rollback` | panic isolation, staged rollback, later handler sees baseline |
| `pre-cancel-then-panic-rollback` | a cancelled stage that panics is rolled back; cancellation does not stick |
| `pre-cancel-no-reason` | no reason → outcome `cancelReason` null, error detail `cancelReason` empty |
| `round-pinning` | handler advances world round after admission → `Expired` at validation, no commit |
| `stale-generation-admission` | stale generation at admission → `StaleEntity`, no handlers |
| `revision-mismatch-explicit` | explicit expected revision mismatch at admission |
| `missing-victim` | absent entity → `NotFound`; zeroed outcome revision/round |
| `dead-victim-admission` | dead victim → `Rejected` / `VictimDead` before handlers |
| `invalid-amount` | negative amount → post-admission `ValidationFailed` / `InvalidAmount` |
| `zero-amount` | zero amount is a valid applied commit (revision advances) |
| `kill-clamp` | world clamps applied amount to remaining health; killed; post runs |
| `lifecycle-revocation` | revoked subscription and deactivated owner are skipped; remaining handler runs |
| `after-panic-commit-stands` | post-handler panic isolated; commit stands; later post handler runs |
| `commit-rejects-revision` | world commit rejects a stale revision after validation; typed error pass-through; no post |
| `unicode-type-too-long` | 65 non-BMP chars = 130 UTF-16 units > 128 → `InvalidDamageType` (R2) |
| `unicode-type-boundary-ok` | 64 non-BMP chars = 128 UTF-16 units → commits (R2) |
| `post-fields-after-pre-adjust` | Stage 3: pre handler changes amount/type; `capture` proves the post snapshot carries original 10, applied 25, type `fire`, victim revision 4, killed false and the correlating `damageId` |
| `post-fields-kill-clamp` | Stage 3: world clamps 25 to 18 health; post snapshot reports applied 18, killed true and victim revision 4 |
| `post-fields-explicit-pins` | Stage 3: explicit revision/round pins succeed; post snapshot reports the committed revision 4 under round 5 |
| `no-post-after-cancel` | Stage 3: vetoed action emits no post; the capture subscription never runs; `post.count = 0` |
| `no-post-after-failed-commit` | Stage 3: revision-rejected commit emits no post; `post.count = 0` |
| `no-post-on-validation-failure` | Stage 3: negative amount fails validation and emits no post; `post.count = 0` |
| `generation-commit-mismatch` | Stage 3: generation advances at commit (slot reuse); `Stale`/`StaleEntity`, no commit, no post, `post.count = 0` |

C#-only tests (not fixtures): owner-thread violations, reentrant callback depth,
`PostDispatchTruncated`, dispatch-time revocation, scheduler/timer bounds
(including zero-delay work and callbacks), command/idempotency keys and
identifier reuse outside the single generation check, and host bridge behavior.
Those remain covered by the C# event/lifecycle/scheduler/host test suites.

Explicit exclusions from the differential matrix: command deduplication/idempotency
(a different layer), scheduler/timers and zero-delay callback bounds (C#-only
scheduling policy), global task release on generation unload (C# scheduler
concern; only the commit-time generation check is representable here), and host
bridge wiring. The opt-in bridge exists and is tested in C#; in Stage 3 it
registers the production `legacy-compat` adapter and exposes registration and
inventory, and a `NextGenAfterDamageDispatcher` exists. The native post-emission
hook and the host post-ingress wiring are owned by task-14 and were still
pending at this writing; the Rust mirror is not wired to the host. These
fixtures define the post contract the native hook must satisfy, not its host
wiring.

## 8. Expected C# actions (for `testing-dx`)

1. Add `DifferentialFixtureTests.cs` under the existing C# test project (the
   owner of the counterpart file is `testing-dx`; fixture files and this README
   are owned by `commands-revision`).
2. Parse each `fixtures/*.fixture` with a small line parser, create
   `EventBus`/`EventOwner`/`DamagePipeline<FakeDamageWorld>`, subscribe handlers
   in listing order, apply `[revocations]`, run `apply_damage`, and compare the
   `[expected]` block per §1–§4.
3. Use C# `FakeDamageWorld` for the state, counters and commit checks; implement
   `[hook] beforeApply` via its `BeforeApply` hook (bump revision / advance round
   / kill). Count successful apply results separately for `world.committedCount`.
4. Do **not** construct an owner-thread guard for these fixtures; owner-thread
   admission is tested separately.
5. Compare handler/fault identity only; never compare messages/exceptions.
6. Do not edit the fixtures to make a language pass; report a mismatch to
   `commands-revision`/lead instead.

Stage 3 additions already coordinated with `testing-dx` (implemented in the C#
runner, static only):

7. Accept `after` action `capture` (and combinations such as `capture;panic`);
   snapshot the immutable `AfterDamageArgs` into `post.count` and the last
   capture's `post.damageId/victim/attacker/originalAmount/appliedAmount/
   damageType/victimRevision/killed`. Assert only the `post.*` keys present in
   the expected block; validate that `ValidateExpectedKeys` accepts the `post.`
   prefix. `post.count` is always asserted when present (0 proves no post).
8. Support `[hook] beforeApply = advanceGeneration` by advancing the fake
   victim's generation before the commit check (e.g.
   `FakeDamageWorld.SetGeneration(victim, generation + 1)`); the resulting
   failure must be `Stale`/`StaleEntity` with only `damageId` added by the
   pipeline.
9. Keep the trace model unchanged: a subscribed `capture` handler that never
   runs (because no post was emitted) must appear in no `after.*` trace entry;
   an invoked `capture` does appear as an ordinary after invocation.
10. Re-scan the fixture inventory after integration; the expected total is 26,
    with the Rust `EXPECTED_FIXTURES` guard listing the same 26 names.
