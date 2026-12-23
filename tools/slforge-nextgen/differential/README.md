# SLForge NextGen — Language-neutral differential fixtures

Status: static artifacts only. **No builds or tests have been run** in the Stage 2
window; everything here is verified by inspection.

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
beforeApply = none|bumpRevision|advanceRound|killVictim   # default none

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
  - `advanceRound`, `bumpRevision`, `killVictim` — mutate the shared fake world;
    these three are admitted on `before` handlers only and are how a fixture
    models another actor between admission and validation.
- `after` handlers accept only `none` or `panic`; after args are immutable in
  both languages. A fixture that needs any other post operation is invalid.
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
  `OperationOutcome::is_success`; both are true only for `Applied` in the damage
  pipeline.

## 5. Rust runner

`cargo test -p slforge-nextgen-runtime --test differential` (NOT RUN; builds are
forbidden in this window) reads every `*.fixture` in `fixtures/`, builds a fresh
pipeline + shared fake world, subscribes handlers in listing order, applies the
revocations, invokes `apply_damage`, and asserts the canonical expectations.
The runner is std-only and has no external dependencies, matching the crate's
constraint. The runtime `src/` changes that close the gaps in §6 are limited to
`result.rs`, `revision.rs` and `pipeline.rs`; `Cargo.toml` gains no
dependencies, and the fixture runner is std-only.

## 6. Gap matrix (task-9)

Closed on the Rust side (this work):

| # | Gap | Rust change |
|---|---|---|
| R1 | Pre-dispatch depth ceiling returned `Rejected`; C# returns `OperationStatus.CallbackDepthExceeded` | Added `OperationStatus::CallbackDepthExceeded`; depth branch now uses it. Structural in Rust; the C# reentrancy tests are the only live path. |
| R2 | `damageType` length counted Unicode scalar values; C# `string.Length` counts UTF-16 code units | Validator counts `encode_utf16().count()`. |
| R3 | Cancellation error omitted `cancelReason` when the reason was absent; C# always includes it (empty string) | Always attach `cancelReason`, empty when none. |
| R4 | Immediate admission `EntityNotFound` lacked the `victim` detail; C# includes it | Added `victim` detail. |
| R5 | `RevisionPrecondition::check` mismatch error lacked `expectedRevision`/`actualRevision` details; C# includes them | Added both details. |

Documented divergences that are **not** closed (rationale in parentheses):

| # | Divergence | Rationale / handling |
|---|---|---|
| D1 | Rust has no owner-thread guard; C# checks the owner thread first (`OwnerThreadViolation`) | By design: the Rust crate is a single-threaded reference mirror and has no host thread identity. Owner-thread admission is a C# host/bridge concern; covered by C# `OwnerThreadTests`, excluded from fixtures. |
| D2 | C# can re-enter dispatch (handlers receive the bus) and hit the depth ceiling / `PostDispatchTruncated`; Rust handlers never receive the bus | Structural: no reentrant path exists in the mirror. `CallbackDepthExceeded` status and `postDispatchTruncated` are present for outcome-shape parity; Rust always reports `false`. Reentrancy/post-depth stay C#-only tests. |
| D3 | C# `ErrorCode` has extra members not reachable from the damage pipeline (`InvalidCommand`, `MissingRevision`, `Unsupported`, `AlreadyProcessed`, `EntityMismatch`, `GenerationMismatch`, `RoundMismatch`, `HandlerFault`, `Disposed`, `RevisionOverflow`); Rust keeps the damage-slice subset. `OperationStatus` also has `Unsupported`/`Duplicate` on the C# side only | Out of the parity scope: the fixture matrix only uses codes the pipeline can produce. Adding unused members would imply coverage that does not exist. |
| D4 | C# `Revision` is `long` with an overflow failure; Rust `Revision` is `u64` and saturates | Fixture domain stays well below the ceiling. Revision exhaustion is outside the damage slice; no live host consumes the mirror. |
| D5 | C# `OperationOutcome.IsSuccess` is `Error is null`; Rust `is_success` is `status == Applied` | `OperationOutcome` can only be built as success/Applied or failure, so the predicates agree for every pipeline result; fixture `isSuccess` matches. |
| D6 | C# `EventFault` carries an exception; Rust carries a panic message | Messages/exception types are excluded from canonical comparison; only handler identity and fault presence are compared. |
| D7 | C# error messages, validation messages and default texts differ in wording | Not canonical; comparison uses codes, status, and details only. |
| D8 | Subscriptions can be revoked *during* C# dispatch (a handler disposes another subscription); not modeled here | The fixtures apply `[revocations]` before dispatch. Lifecycle during dispatch is covered by the C# lifecycle tests and the Rust bus's snapshot semantics; not part of this fixture set. |
| D9 | The C# host bridge now exists but is opt-in and proposal-only: it dispatches only the `BeforeDamage` pre-phase, never commits, never emits `AfterDamage`, and has no production handler registration. The native integration that applies the proposal and would deliver a real post hook is still follow-up work | Ownership is documented in `docs/nextgen/STATE-OWNERSHIP.md`; the fixtures cover the pure reference pipelines, not host wiring. Bridge behavior is covered by C# `HostBridgeTests` and `BeforeDamageBridgeTests`. |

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

C#-only tests (not fixtures): owner-thread violations, reentrant callback depth,
`PostDispatchTruncated`, dispatch-time revocation, and cross-language bridge
behavior. Those remain covered by the C# event/lifecycle test suites.

Explicit exclusions from the differential matrix: command deduplication/idempotency
(a different layer), scheduler/timers, lifecycle generation reuse, and host
bridge wiring. The proposal-only bridge exists (opt-in, no commit, no
`AfterDamage`) and is tested in C#; the Rust mirror is not wired to it.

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
