# Deferred Scheduler Budget, Unload and Identity-Reuse Audit (Stage 3, task-16)

Status: **IMPLEMENTED + STATIC AUDIT** (2026-12-23). No build or test has been run for
these changes: the Stage 3 constraints forbid heavy builds/tests, so every
RUNTIME VERIFIED claim is **NOT RUN**. The runtime evidence column below is
deliberately empty. Static checks were brace/paren balance and source review only.

Owner: Agent 4 `lifecycle-scheduler`. Write scope: Runtime `Scheduling/`,
`Lifecycle/`, `Threading/`; tests `SchedulerBudgetTests.cs` and new `Lifecycle*`
test files; this document. No changes were made to `Hosting/`, `DECISIONS.md`,
or the lead-owned test files.

Related decisions: **D-018** (per-tick scheduler budget, accepted; see
`DECISIONS.md` and STAGE3-PLAN) and **D-021** (entity-identifier reuse audit,
pending; this document supplies the audit). No identity semantics were changed.

---

## 1. Zero-delay starvation in the Stage 2 scheduler

### What the Stage 2 code did

`DeferredScheduler` (at checkpoint `74de9019`) kept due work in a
`PriorityQueue<Entry, (long DueTick, long Sequence)>` ordered by due tick, then
scheduling sequence. `RunDue()` looped until the queue had no entry due at or
before the current tick. It had **no per-pass or per-tick entry limit**.

Two properties combine to starve the host tick:

1. `Schedule(generation, delayTicks: 0, callback)` computes
   `due = clock.Tick + 0 = current tick`; it does not become due "next tick".
2. Due work is ordered by `(dueTick, sequence)`. A callback that runs at tick
   `T` and schedules more zero-delay work creates entries with due tick `T` and
   a sequence **later** than every entry already queued, so the same pass keeps
   finding them after the currently queued entries.

A callback that reschedules itself (or a chain of callbacks, or a branching
producer) at delay 0 therefore never lets `RunDue()` return. Since the host is
expected to call `RunDue()` once per game tick on the tick thread, the game's
tick never completes and other systems stop advancing. This is a liveness bug,
not a fairness nicety: unbounded work in one tick, with no recovery.

The Stage 2 tests only scheduled small finite amounts of work (single-digit
counts, one 50-entry load test at most), so none of them exposed the loop. A
`RunDue()` that never returns cannot be observed by a unit test without a
budget; these new tests instead pin the bounded behaviour and, with
`int.MaxValue`, demonstrate the legacy pass completing a chain far larger than
the default budget inside one tick (1,100 entries, more than the 1,024 default).

### Why a budget (and not, say, a recursion guard)

The scheduler is a queue of due work, not a recursive call chain, so recursion
depth is irrelevant. A time-based guard would introduce a wall clock into a
deterministic scheduler and make results depend on machine speed. The only
fully deterministic bound available is a limit on the number of queue entries
dequeued per tick, which is what D-018 requires.

---

## 2. D-018: bounded per-tick work budget

### 2.1 API (additive only)

| Member | Shape | Notes |
|---|---|---|
| `DeferredScheduler.DefaultMaxEntriesPerTick` | `public const int = 1024` | The D-018 default. |
| `DeferredScheduler(IGameClock? clock = null, RoundEpochSource? epochs = null, int maxEntriesPerTick = DefaultMaxEntriesPerTick)` | optional third parameter | Existing two-argument construction is source-compatible. |
| `DeferredScheduler.MaxEntriesPerTick` | `public int { get; set; }` | Must be `>= 1`; `int.MaxValue` is the explicit opt-out (Stage 2 semantics). Throws `ArgumentOutOfRangeException` for `<= 0`, both in the constructor and the setter. |
| `DeferredRunResult.CarriedOver` | `int`, positional parameter #8, default `0` | Entries still queued and due when the budget stopped this pass; `0` unless the budget was exhausted. |
| `DeferredRunResult.BudgetExhausted` | `bool`, positional parameter #9, default `false` | `true` only when a pass stopped on the budget while due entries remained queued. |

Existing positional fields (`Executed`, `Cancelled`, `StaleGeneration`,
`StaleEpoch`, `InvalidToken`, `NextDueTick`, `Faults`) and
`DeferredRunResult.Empty` are unchanged. No scheduling, cancellation, token,
lease or validation call changed.

`int.MaxValue` disables the cap explicitly: `_workedThisTick` is a `long`, so
the counter (and `int.MaxValue + 1` after the last comparison) does not
overflow.

### 2.2 What counts against the budget

**One budget unit per queue entry dequeued.** That includes:

- an executed callback (including one that throws — faults are isolated as before);
- a dequeued tombstone of a handle already closed by an earlier callback in the
  same pass (cancelled, or generation-unloaded);
- an entry rejected at due time as stale generation, stale epoch, or invalid
  token, and the validator fault when the validator throws;
- a repeating entry that is re-armed and then executed.

So the pass's loop iterations, not just callback invocations, are bounded. A
queue full of cancelled or stale entries cannot spin the pass either.

Work that is *never* dequeued, e.g. an entry not yet due, does not consume
budget.

### 2.3 Per-clock-tick sharing and exact reset rule

The consumed counter belongs to the **shared `IGameClock` tick**, not to a call.

- At the start of a `RunDue()` pass, if `clock.Tick` differs from the tick
  recorded on the previous pass, the consumed counter resets to zero and the
  recorded tick becomes `clock.Tick`.
- Every `RunDue()` call made at the same clock tick shares what is left of that
  tick's budget. A second call in the same tick cannot bypass the cap.
- With the default `GameClock` / `VirtualGameClock`, the tick changes only when
  the host calls `Advance` (or `Set`). There is no timer, thread or wall-clock
  fallback in the scheduler.
- If the host advances the clock without calling `RunDue`, the next pass runs at
  the new tick with a fresh budget. That is intended: no clock advancement means
  no new tick, and a clock advancement means the host has granted the next tick.
- A denied nested/concurrent `RunDue()` (the existing `_running` guard) still
  returns `DeferredRunResult.Empty`; it neither consumes budget nor resets the
  per-tick counter.

Changing `MaxEntriesPerTick` at runtime is allowed and affects the remainder of
the current tick: lowering it below the consumed count stops the next pass until
the tick changes; raising it lets the next pass at the same tick process the
difference. Changing the limit never drops, reorders, or reschedules work.

The host contract is therefore: **call `RunDue()` at most once per tick on the
tick thread, and advance the shared clock once per tick.** Calling it more
often is safe and cannot exceed the per-tick bound; it simply processes less
per call.

### 2.4 Budget exhaustion: carry-over, ordering and loss-freedom

When the budget is exhausted and the next queued entry is already due, the pass
stops **without dequeuing that entry**. Everything still queued is untouched:

- due tick and scheduling sequence are preserved; the queue is not rebuilt;
- the handle stays pending (`IsPending == true`, `PendingCount` unchanged,
  `NextDueTick` at or before the stopped tick);
- its generation lease stays registered (an unload during the gap still revokes
  it, and a repeating handle still holds its lease);
- the `CarriedOver` count includes tombstones still queued at that point;
- the dequeued unit that pushed the counter to the limit was fully processed:
  its handle state and lease were settled before the callback ran, exactly as in
  Stage 2.

On the next pass (normally the next tick), the queue is ordinary priority
order again. A carried entry has a due tick earlier than or equal to work due
later, so it runs first; among equal due ticks, the older sequence wins. New
zero-delay work created by a callback gets a later sequence and cannot overtake
work that was already queued. Nothing is dropped, duplicated, or executed twice:
a one-shot entry is removed from the queue on dequeue; a repeating entry is
re-armed before its callback, so a callback that throws or cancels its own
handle cannot lose the re-arm or leave the queue inconsistent, exactly as in
Stage 2.

`CarriedOver` and `BudgetExhausted` describe the state **at the moment the pass
stopped**. The pass does not scan the queue afterwards, so an entry scheduled by
a callback and still due is counted; entries not yet scheduled are not. If a
pass runs out of budget but nothing is due at that moment, it is not
"exhausted" (`BudgetExhausted == false`, `CarriedOver == 0`), because no work was
deferred. With `BudgetExhausted == false`, `CarriedOver` is always `0`.

### 2.5 Fairness: what is guaranteed, and the limit

Guarantees with the finite default:

- A zero-delay self-rescheduling chain, or any zero-delay producer, consumes at
  most `MaxEntriesPerTick` dequeues in a tick. The tick thread returns.
- Other due work that was already queued before the chain's newest links runs
  before those links (sequence order), and anything left after the budget is
  carried to the next tick.
- Repeating work re-arms at `now + interval`, not at the old due tick, so a
  repeating entry cannot spin the same tick and a clock jump cannot produce a
  catch-up burst. An interval of 1 is the worst case: one execution per tick per
  repeat, which stays within the budget.
- Per-tick cost is bounded whether the producer is one chain, many producers or
  a queue full of tombstones.

**Documented limit (unchanged priority semantics):** the budget bounds cost,
not queue growth. A producer that keeps enqueuing entries with an *earlier* due
tick than other work (e.g. `ScheduleAt(gen, 0, ...)` while the host is at tick
`N`) still runs ahead of later-due work — the priority queue cannot tell a
malicious earlier deadline from a legitimate one. If such producers add work
faster than the budget drains it, the queue grows and later-due work is delayed,
though each tick stays bounded. Preventing that requires admission control or
quotas per generation/token (out of scope for D-018; would be a new ADR).
Likewise, a steady stream of zero-delay work at the current tick is served
before work due later, by design.

### 2.6 Compatibility, migration and existing tests

- Additive only: a new constructor parameter with a default, a new property, and
  two new result fields with positional defaults. Source-compatible for existing
  callers (`new DeferredScheduler(clock, epochs)`, `DeferredRunResult.Empty`,
  all `Schedule*` methods). No wire, contract, public-event or identity change.
- **Default behaviour changes** only for a tick that would dequeue more than
  1,024 entries. Such a tick now spreads across ticks; below the budget the
  observable results are identical to Stage 2 (same order, same counters, same
  faults, same close reasons). The old behaviour remains available through
  `maxEntriesPerTick: int.MaxValue` or by setting `MaxEntriesPerTick` to
  `int.MaxValue`.
- All existing `DeferredSchedulerTests`, `LifecycleTests` and the
  `SLForge.Testing` scheduler harness use below 1,024 entries per tick, so they
  are unaffected. This is reasoned statically, not measured: the test project
  was not built or run. No existing test was modified for the budget.
- `SLForge.Testing.SchedulerHarness` (owned by `testing-dx`) already exposes an
  optional `maxEntriesPerTick` constructor parameter defaulting to
  `DeferredScheduler.DefaultMaxEntriesPerTick` and passes it to the scheduler;
  it therefore inherits 1,024 unless a test overrides it. `Pulse()` and repeated
  `RunDue()` calls at one tick share the same per-tick budget; `AdvanceFrame`
  advances the clock and opens a new one. `RunNextDue()` can re-run at the same
  tick if the carried work's due tick equals the current clock tick: the budget
  is shared, so it will not bypass the cap.
- No production code schedules deferred work yet (only the test project and the
  testing harness reference the scheduler), so there is no host migration to
  perform. When the host adopts the scheduler it must call `RunDue()` per tick.

---

## 3. Global/unscoped task release on generation unload — audit

Audited code: `Scheduling/DeferredScheduler.cs` (`Schedule`, `ScheduleAt`,
`ScheduleRepeating`, `ScheduleGlobal`, `ScheduleGlobalAt`, `CancelGeneration`,
`CancelByToken`, `CancelAll`, `Dispose`, `CloseLocked`, `CloseFromLease`) and
`Lifecycle/PluginGeneration.cs` (`RegisterLease`, `TryUnload`, `Unload`,
`Leases`). Tests: `SLForge.NextGen.Tests/LifecycleGlobalTaskTests.cs` (new).

### 3.1 Ownership model (verified in source)

| How work is created | Generation owner | Generation lease | Revoked by its generation's unload | Survives a round change |
|---|---|---|---|---|
| `Schedule` / `ScheduleAt` / `ScheduleRepeating` (default scope) | yes | yes | yes, close reason `GenerationUnloaded` | no; `StaleEpoch` at due time |
| `Schedule` / `ScheduleAt` / `ScheduleRepeating` with `DeferredScope.Global` | yes | yes | **yes**, close reason `GenerationUnloaded` | yes (epoch check skipped) |
| `ScheduleGlobal` / `ScheduleGlobalAt` | no | no | **no** | yes |

`DeferredScope.Global` exempts work from round-epoch changes only; it is not a
claim of generation independence. `ScheduleGlobal` is the unscoped/unowned
path. This distinction is now pinned by tests so future changes cannot quietly
flip it.

### 3.2 Unload path and findings

- Generation-scoped work registers a lease whose revoke action is
  `handle.CancelFromGenerationUnload`; `PluginGeneration.TryUnload` revokes the
  ledger, which calls `CloseFromLease` → `CloseLocked(..., GenerationUnloaded,
  removeFromOpen: true)`. The close removes the handle from the open set and
  releases its lease, so the ledger is empty after unload. The already-queued
  tombstone is reported as `StaleGeneration` only when a later pass dequeues it.
- Unscoped global work has `Owner == null` and no lease. It is not in any
  generation's ledger, so a generation unload cannot reach it. This remains true
  when its due tick is reached, after round changes, and when a different
  generation owns other pending work.
- `CancelGeneration(id)` closes only entries whose `Owner` matches that exact
  `GenerationId`; unscoped global work and other generations' work are not
  touched. It closes with `Cancelled` (not `GenerationUnloaded`), and the lease
  is released.
- Unload of a generation whose work was already cancelled is a no-op for the
  remaining work; the earlier cancellation reason is preserved.
- Idempotent unload: a second revoke does not run close actions again (see the
  existing `LifecycleTests` lease tests and `TryClose`'s compare-exchange).
- Global work has no owner, but it is still reachable for deliberate shutdown:
  `CancelByToken(filter)` matches it by token, `CancelAll()` cancels it, and
  `Dispose()` closes it with `SchedulerDisposed`. Token validation at due time
  still runs for global work (non-empty token and a configured validator).
- No leak was found: pending count is derived from the open-handle set; closed
  global handles are removed on completion/cancellation/dispose; generation and
  scheduler shutdown release all leases.

### 3.3 Limits and host obligations

- An unscoped global task outlives its scheduling generation forever unless a
  token filter, `CancelAll()`, scheduler disposal, or a failed token validation
  ends it. This is intentional ("use only for work that really must outlive
  generations/rounds"), but a host must own the shutdown policy. The scheduler
  does not infer a lifetime for ownerless work.
- If a future host wants to register work from a plugin context but let it
  survive that plugin's unload, it must call `ScheduleGlobal`/`ScheduleGlobalAt`
  and keep its own cancellation token; passing the generation with
  `scope: Global` will (correctly) still revoke it on unload.
- Global work is not exempt from the per-tick budget; it competes in the same
  queue by `(dueTick, sequence)`.

### 3.4 Audit test matrix

| Test (`LifecycleGlobalTaskTests`) | What it pins |
|---|---|
| `Unload_Generation_KeepsUnscopedGlobalWork_AndOtherGenerationsWork_Running` | A's unload revokes only A's work; unscoped global and B's work still run; no stale/leak; A's ledger empty. |
| `Unload_GlobalScopeWorkOwnedByGeneration_IsRevoked_WhileUnscopedGlobalSurvives` | `scope: Global` + owner is revoked on unload; unscoped global runs after unload and round change; both stale reasons counted correctly. |
| `Unload_UnscopedGlobalWork_IsNotInAnyLeaseLedger_AndCancelGenerationLeavesItAlone` | Global work is absent from lease ledgers; owner cancellation hits only the owner; later unload doesn't touch it; cancelled vs stale classification. |
| `Unload_GlobalWork_HasNoOwnerLease_ButTokenAndDisposeStillReachIt` | Token filter cancels global work; unload tombstone and token tombstone classified separately; dispose cancels remaining global work with `SchedulerDisposed`; no run after dispose. |

Acceptance mapping: AC-POST-05 (stale/unload invalidation) and the task-16
"global task release" requirement.

---

## 4. Entity-identifier reuse audit (D-021)

Audited code (read-only): `Runtime/Hosting/HostCombatantIdentity.cs`, used by
`Runtime/Hosting/ProposalOnlyBeforeDamageBridge.cs`. Tests:
`SLForge.NextGen.Tests/LifecycleIdentityReuseTests.cs` (new). The existing
`HostBridgeTests.IdentityMappingUsesDurableFields` (testing-dx-owned) already
covers one durable/fallback example and is not duplicated.

No other production code maps host identity to `EntityId`: the only other
`EntityId` references are the damage contract types, the bridge parameters and
`DeferredToken` correlation, which pass ids through unchanged.

### 4.1 The mapping, precisely

`HostCombatantIdentity.FromHost(connectionId, playerId, netId, incarnation)`:

1. If `playerId == 0 && netId == 0 && incarnation == 0`:
   - `connectionId == 0` → `EntityId.None` (value 0);
   - otherwise a 64-bit FNV-1a hash of `(uint)connectionId` followed by a
     fixed 64-bit connection-fallback domain constant
     `0x636F6E6E65637469`.
2. Otherwise a 64-bit FNV-1a hash of `(uint)playerId`, then `incarnation`, then
   `netId`, in that fixed order (offset basis `14695981039346656037`, prime
   `1099511628211`).
3. Any hash value of 0 is remapped to 1, so no present identity reads as
   `EntityId.None`. `EntityId` stores the same 64 bits as a signed `long`
   (`unchecked` cast); all values are opaque.

### 4.2 Guarantees (pinned by tests)

- **Durable fields decide identity.** If at least one durable field is non-zero,
  the connection id is ignored entirely: the same tuple with a different
  (reused) connection id maps to the same `EntityId`
  (`IdentityReuse_ConnectionIdIsIgnoredWhenDurableFieldsArePresent`).
- **Sessions with a bumped incarnation are distinct.** Same player/net id with
  incarnation 100 versus 101 maps to different ids, even with a reused
  connection id (`IdentityReuse_IncarnationSeparatesSessions_AndTheHostMustCaptureIt`).
- **Deterministic.** The same tuple always maps to the same id in a process, and
  the hash constants are fixed (no random seed, no process-specific salt, no
  culture dependence), so the same tuple maps to the same id across processes.
  The cross-process statement is a source-level property of the fixed FNV-1a
  constants; the test only checks same-process determinism.
- **Domain separation for common cases.** For sampled connection ids 1..32, the
  connection-fallback id differs from the durable id built from the same numeric
  value (`IdentityReuse_FallbackAndDurableDomainsAreSeparatedForSampledInputs`).
- **Field order and field width matter.** Player id and net id swapped map to
  different ids; a different net id changes the id; fixed-position mixing means
  no field-boundary ambiguity (`IdentityReuse_MappingIsDeterministic_AndMixesFieldOrder`).
- **Present values never become the empty identity.** All-zero fields map to
  `EntityId.None`; a negative player id is still a present, durable field (hashed
  as its unsigned 32-bit pattern), not absent; sampled non-zero tuples never map
  to `EntityId.None`.
- **`HasDurableIdentity`/`Describe` agree with the decision.** They report the
  same branch the mapping takes: durable hash whenever any durable field is
  non-zero, connection fallback only when all are zero.

### 4.3 Limits (documented, not defects to fix without an ADR)

- **64-bit hash collision is possible.** FNV-1a is not collision-resistant and a
  64-bit space collides with probability rising with the number of identities.
  The mapping is a correlation handle, not a proof of identity. Where exact
  identity matters, use `DamageId` or a future explicit identity contract.
- **The hash is not cryptographic and not an authorization token.** Do not use
  `EntityId` for security decisions. The hash is unkeyed; anyone who can choose
  durable fields can search for collisions offline (the fields are host-captured
  today, which limits this).
- **A connection-only identity cannot survive reconnects.** With no durable
  field captured, two sessions reusing the same local connection id map to the
  same id by construction
  (`IdentityReuse_ReusedConnectionWithoutDurableFields_IsADocumentedCollisionLimit`).
  The fallback is explicitly best-effort for a host that did not capture durable
  identity. It is not a guarantee.
- **Session separation depends on the host capturing a changed incarnation (or
  another changed durable field).** If the host reports the same player id/net
  id and incarnation 0 for two sessions, both sessions map to the same id; the
  mapping cannot invent information the host did not capture.
- **The remap of hash 0 to 1 merges the two tuples hashing to 0 and 1.** This is
  intentional so a present identity is never `EntityId.None`, at the cost of a
  ~2^-63-class extra collision opportunity.
- **Session-scoped, not a persistent key.** Values are stable but not allocated
  by a registry; never persist them across rounds or use them as database keys.
  Recompute from host fields per event.

### 4.4 D-021 verdict

The identity mapping **already meets the audit requirement** when read with its
documented limits: durable tuples are stable and incarnation-separated, the
connection id is never used while a durable field exists, and the fallback is
clearly scoped as best-effort. The gaps are host-capture obligations (capture
durable fields; bump incarnation) and the inherent 64-bit-hash limits, not
mapping bugs. The new tests pin those limits. **No identity-semantics change was
made, and none is proposed for Stage 3.** If a collision-free or attacker-
resistant identity is required in a later stage, that is a new ADR (e.g. a
host-allocated monotonic or registry-backed id, or a keyed hash), and it would
need `Hosting`/contract coordination with `event-runtime` as required by D-021.

---

## 5. Tests added and verification status

New files, all under `slforge/nextgen/SLForge.NextGen.Tests/`:

### 5.1 `SchedulerBudgetTests.cs` — 8 tests

| Test | Covers |
|---|---|
| `Scheduler_ZeroDelaySelfReschedulingChain_IsBoundedPerTick_AndResumesWithoutLoss` | The starvation scenario: budget 4, a 10-link zero-delay self-rescheduling chain stops at 4 per tick, resumes on the next two ticks, all 10 links run once, no pending handle or lease leaks. |
| `Scheduler_NewZeroDelayWork_DoesNotOvertakeAlreadyQueuedSameTickWork` | Work queued earlier this tick (B, C) runs before zero-delay work (D) created by A during the pass; D is carried and runs next tick. |
| `Scheduler_BudgetCarryOver_RunsBeforeLaterDueWork_InDueThenSequenceOrder` | Carried tick-0 work Z runs before work due at tick 1, preserving due/sequence order across ticks. |
| `Scheduler_BudgetCountsCancelledTombstones_AndCarriesLiveWork` | Budget 2 is spent on two cancelled tombstones; the two live entries are untouched and carried; no live callback runs that tick. |
| `Scheduler_RepeatingEntry_CountsAgainstBudget_AndReArmsBeforeCallback` | A repeat counts as one unit, re-arms at `tick + interval` before running, survives the budget stop, and later runs at the re-armed tick; cancellation still releases the lease. |
| `Scheduler_DefaultBudget_Is1024_AndIntMaxValue_RestoresUnboundedLegacyPass` | Default constant and effective budget are 1024; a 1,100-link chain stops at 1,024 and finishes (76) next tick; with `int.MaxValue` the same chain completes in one pass (Stage 2 semantics). |
| `Scheduler_PerTickBudget_IsSharedByRunDueCallsAtTheSameTick_AndResetsWhenTheClockAdvances` | Same-tick second `RunDue` executes nothing and reports `BudgetExhausted`/`CarriedOver`; a clock advance opens a new budget and the carried entry runs. |
| `Scheduler_BudgetOption_RejectsNonPositiveValues_AndRaisingItMidTickAllowsMoreWork` | `<= 0` is rejected by constructor and setter; raising the limit mid-tick lets the carried entry run at the same tick; a rejected update leaves the old value. |

### 5.2 `LifecycleGlobalTaskTests.cs` — 4 tests

Listed in §3.4.

### 5.3 `LifecycleIdentityReuseTests.cs` — 7 tests

| Test | Covers |
|---|---|
| `IdentityReuse_ConnectionIdIsIgnoredWhenDurableFieldsArePresent` | Connection-id reuse does not change a durable identity; durable hash differs from fallback. |
| `IdentityReuse_ReusedConnectionWithoutDurableFields_IsADocumentedCollisionLimit` | The fallback is deterministic and connection-only; the collision limit is stated as the fallback's contract. |
| `IdentityReuse_IncarnationSeparatesSessions_AndTheHostMustCaptureIt` | Incarnation bumps separate sessions; without a captured change, the mapping cannot separate reconnects. |
| `IdentityReuse_FallbackAndDurableDomainsAreSeparatedForSampledInputs` | Same numeric value in fallback vs durable path differs for sampled connections 1..32. |
| `IdentityReuse_AllZeroIsTheEmptyIdentity_AndSampledNonZeroTuplesAreNeverEmpty` | All-zero → `EntityId.None`; sampled non-zero tuples never map to `None`. |
| `IdentityReuse_MappingIsDeterministic_AndMixesFieldOrder` | Determinism; swapped player/net ids differ; negative player id is present and durable. |
| `IdentityReuse_DescribeMatchesTheDocumentedMappingChoice` | `HasDurableIdentity`/`Describe` agree with the branch taken. |

### 5.4 Verification

| Check | Result |
|---|---|
| Source review of budget loop, carry-over and lease handling | STATIC AUDIT done (this document, §1–§4) |
| Brace/paren balance of the four edited/new C# files | STATIC CHECK passed (brace/paren counts balanced) |
| `dotnet build` / `dotnet run` test harness | **NOT RUN** — forbidden in Stage 3 without permission |
| New tests executed | **NOT RUN** |
| Existing tests executed | **NOT RUN** |
| Runtime verification of the starvation fix | **NOT RUN** (only the bounded unit scenario exists) |

Deferred commands (for a later permitted runtime window; do not run in Stage 3):

```
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --filter SchedulerBudget
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --filter LifecycleGlobal
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --filter LifecycleIdentity
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
```

The 19 tests above are expected to be discovered by the reflection runner
automatically (SDK-style test project; new `.cs` files are included). This is a
static expectation, not an executed result. A runtime check should confirm the
discovered count rises by 19 and record the actual output.

---

## 6. Summary of files and behaviour changes

| File | Change |
|---|---|
| `slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/DeferredScheduler.cs` | D-018 budget: `DefaultMaxEntriesPerTick = 1024`, optional ctor parameter, validated `MaxEntriesPerTick` property, per-clock-tick consumed counter (reset only when `IGameClock.Tick` changes), dequeued-entry accounting (callbacks, tombstones/stale/invalid, re-arms), carry-over without touching queued entries, `CarriedOver`/`BudgetExhausted` result fields, docs. `HasDueWork` helper removed (the loop now stops explicitly). No change to cancellation, validation, ordering or repeat semantics below the budget. |
| `slforge/nextgen/SLForge.NextGen.Tests/SchedulerBudgetTests.cs` | New; 8 deterministic budget tests. |
| `slforge/nextgen/SLForge.NextGen.Tests/LifecycleGlobalTaskTests.cs` | New; 4 generation-unload/global-work audit tests. |
| `slforge/nextgen/SLForge.NextGen.Tests/LifecycleIdentityReuseTests.cs` | New; 7 identity-reuse audit tests. |
| `docs/nextgen/SCHEDULING-BUDGET.md` | This document (audit + ADR + test inventory + limits). |

Not changed: `Hosting/**` (identity mapping read-only audited),
`Lifecycle/**` (audited only; no defect requiring a change was found),
`Threading/**`, `DECISIONS.md`, `STAGE3-PLAN.md`, all lead/testing-dx-owned test
files, `SLForge.Testing/**`.

## 7. Residual risks and recommendations

1. **Host adoption contract.** Once a host calls `RunDue()` per tick, it must not
   call it in a loop at a single tick expecting the queue to drain; with the
   default it will not drain more than 1,024 entries per tick. This is the
   intended bound.
2. **Adversarial earlier-due producers** can still delay later-due work by
   queue growth (see §2.5). A future per-generation quota or admission control
   would need an ADR.
3. **Lease-held carried work.** A budget stop keeps leases alive until the entry
   runs or is revoked. A carried repeating task on an unloaded generation is
   still revoked by its lease (unload works while carried). No lease is leaked in
   the tests.
4. **Entity identity is 64-bit hash based.** For collision-free or
   authorization-grade identity, a new ADR and Hosting coordination are needed;
   not a Stage 3 change.
5. **Runtime evidence is absent.** Static reasoning and source audit cannot
   replace executing the harness. Record the 19 new tests in the runtime window
   before upgrading any status.
