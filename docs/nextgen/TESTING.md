# SLForge NextGen — Testing Guide

> **Status: EXECUTED, 2026-12-23.** Q-02..Q-04 passed on Windows and Linux, and
> the Q-05 native ON witness passed on Windows at **witness-only** scope. See
> [ACCEPTANCE.md](ACCEPTANCE.md) and [BUILD-QUEUE.md](BUILD-QUEUE.md) for actual
> counts and evidence. Text below that describes expectations "until run" is
> retained as command reference; the authoritative status is the execution record.

This guide covers the C# damage-slice test harness, the Rust mirror tests, the
static validators, the acceptance mapping, and the known coverage gaps.

## Harness

`slforge/nextgen/SLForge.NextGen.Tests` is a console program, not a
`dotnet test` project. The harness itself has **no direct NuGet dependencies**:
no xUnit, NUnit, MSTest or mocking package. It targets `net8.0`, references
`SLForge.NextGen.Runtime`, `SLForge.NextGen.Contracts`, the test-only
`SLForge.Testing` support library and the Greenfield `SLForge.Host.Game`
project, and discovers **public instance** methods marked `[Test("...")]` on
non-abstract classes by reflection.

> **Test class rule (enforced statically):** every test class must be a
> non-static, non-abstract class with `public void`, parameterless test methods.
> The runner skips abstract types (a C# `static class` is abstract) and only
> binds public instance methods. A guard cannot rely on the runner's silence, so
> `tools/slforge-nextgen/test-discovery-guard.ps1` scans every test source and
> rejects any `[Test]` declaration the reflection runner cannot discover: static,
> abstract or interface enclosing types; non-public, static, abstract, extern or
> `async` methods; methods with parameters or a non-`void` return; attributes on
> fields/properties/types; and stacked attributes that could hide the method. The
> scan masks comments, strings and chars first, so a documented `[Test]` does not
> count. `validate.ps1` runs both the scan and a self-test of the guard: deliberately
> bad fixture files must be rejected and a good fixture accepted, after which the
> temporary fixtures are removed. Any regression in this guard is a static
> validation failure, not only a lower count.
>
> The `--list` count from a real Q-03 run must equal the `validate.ps1` static
> inventory. A lower count is a failure, not a passing subset.

- Execution order is deterministic: test types by full name (ordinal), methods
  by name (ordinal). Subscription/load order is therefore never implied by the
  order tests run in.
- `--filter <substring>` runs only tests whose display name contains the
  substring; `--list` prints the inventory; `--help` prints usage.
- **Discovered-vs-executed accounting.** `TestRunSummary` records `Discovered`
  and `Executed`; `Skipped = max(0, Discovered - Executed)`. A run is consistent
  only when at least one test was discovered, every discovered test executed,
  no test was skipped and `Results.Count == Executed`. `Success` requires a
  consistent accounting and zero failures, so a test that is discovered but not
  executed (for example because a filter was misapplied or the runner skipped a
  type) can never be reported as success. The summary keeps the `TOTAL` line and
  adds `ACCOUNTING: discovered=... executed=... passed=... failed=... skipped=... (accounting: OK|MISMATCH)`.
  `RunnerAccountingTests.cs` pins five summary states: full execution, missing
  execution, zero discovered tests, a failed test and an extra execution.
- Exit code `0` only when at least one test was discovered and all discovered
  tests executed and passed. Any failure, an empty selection, no discovered
  tests, an accounting mismatch or an unknown argument returns non-zero (`1` for
  test/accounting failure, `2` for a bad argument).
- Each failure reports the causing test and the assertion message. Handler
  exceptions are isolated by the event bus, so tests capture handler-observed
  values and assert them outside the handler; a test failure inside a handler
  cannot be silently swallowed.

Supporting files: `TestFramework.cs` (attribute, `Assert`, discovery, runner),
`Program.cs` (CLI/exit codes), `TestPaths.cs` (repo-root resolution),
`FakeDamageWorld.cs` (in-memory `IDamageWorld` with revision, generation, round
and counter state used by the pipeline tests).

Current static inventory (scan at HEAD `19fc3457` on 2026-12-24; also
checked by `validate.ps1`): **162 `[Test]` methods across 26 test-bearing
files** (30 C# files in the tests project including the runner and support
code). The accepted Stage 3 baseline is 141 tests across 22 test-bearing files
at `6a608dae`, the Stage 1 baseline of 72 plus 28 Stage 2 tests plus 41 Stage 3
tests. There have been 21 additions since with no removals: 12 Stage 4
registration/multi-plugin tests in `05d7cf6b`, one round-epoch regression in
`91ed024b`, five ADR-WP0-05 cancellation regressions in `3b232da1`, and three
round-scoped command idempotency regressions in `19fc3457`. Only the
141-test baseline has recorded C# execution evidence (Q-03); the 21 newer tests
are NOT RUN. The earlier 159-test scan at `f0cd8f52` remains recorded in
[TEST-INVENTORY-REV-0602.md](reviews/TEST-INVENTORY-REV-0602.md), with a
`19fc3457` amendment for the three additions; see that file for the per-file
and per-test reconciliation. All additions are public instance
methods on non-abstract classes and pass the static discovery guard. A future
`--list` count must equal the current static inventory (162 at `19fc3457`) before
that run is treated as executed evidence.

## Test-support scaffold (`SLForge.Testing`)

`slforge/nextgen/SLForge.Testing` is a **test-support only** project (a member of
`SLForge.NextGen.sln` and referenced by the tests project). It owns no production
policy and changes no runtime behaviour.

- `VirtualGameClock` wraps the runtime `GameClock`/`IGameClock` and lets a test
  set/advance the virtual time without sleeping.
- `SchedulerHarness` wraps `DeferredScheduler` over that clock for deterministic
  due-order/repeat/cancel tests (`SlForgeTestingHarnessTests.cs`, 3 tests). Its
  optional `maxEntriesPerTick` argument passes the D-018 per-tick budget to the
  production scheduler. After a budget-exhausted pass, `RunNextDue()` does not
  advance the clock and shares the already-spent tick budget; carry-over resumes
  with `AdvanceFrame(1)` (`SchedulerLoadTests.cs` pins this).
- `DeterministicIds` is a monotonic, scenario-scoped correlation-id source for
  damage/event ids; `FaultPlan` is invocation-counted fault injection (names the
  1-based calls that throw and records calls/faults); both are single-threaded
  and use no clock or randomness.
- `AfterDamageIngressHarness` wraps the production
  `NextGenAfterDamageDispatcher` over a fresh or shared bus. Scenarios register
  post handlers and call `DispatchCommitted` once per simulated native committed
  action; the applied amount, post-commit revision and killed flag are inputs
  from the committed action, never derived by the harness. It neither commits nor
  synthesizes an event; duplicate suppression and dispatch belong to the
  production dispatcher.
- The project is a member of `SLForge.NextGen.sln`. It was built in Q-02 and
  executed in Q-03 on both OSes.

## Host bridge tests and identity mapping

`HostBridgeTests.cs` (6 tests) and `BeforeDamageBridgeTests.cs` cover the real
Greenfield ingress (`GameNotifications.BeforeDamage`) and the
`ProposalOnlyBeforeDamageBridge` in-process. They are **not** a game/server
integration and do not assert native HP; they prove the wiring contract under
D-017:

- **Flag OFF** (`SLFORGE_NEXTGEN_BEFORE_DAMAGE` unset or not `"1"`): no NextGen
  bridge exists and the legacy SDK `Events.Player.Hurting` subscriber runs as
  before (a legacy probe rewrites the damage amount).
- **Flag ON**: one managed pre-damage path owns the event. NextGen handlers run
  first, then the authentic legacy SDK damage loop (the production
  `legacy-compat` row, registered at host startup) runs exactly once with the
  resulting amount and sticky cancellation. `HostBridgeTests` loads a real SDK
  probe and asserts both sides ran once and that the legacy proposal is the
  returned value. A plugin that registers both models gets two documented
  deliveries; that duplication is visible in the bridge inventory (the NextGen
  row plus the `legacy-compat` row), not silent.
- **Veto and cancellation**: a NextGen veto is sticky and the legacy loop still
  runs; a legacy observer probe proves it saw `IsCancelled == true` (it reports 5
  for a vetoed event and 7 for an unvetoed one). A seed veto is visible to
  NextGen handlers and remains set afterwards.
- **ON + zero handlers**: the native seed reaches the legacy loop; legacy is not
  bypassed and its subscriber still changes the proposal. A seed cancellation is
  preserved and stays sticky.
- **Failures**: an invalid handler amount is a typed failed proposal (the host
  discards it and keeps the seed); the host records a `"nextgen-before-damage"`
  failure operation and then still runs the legacy loop. No exception escapes
  the ingress and no post event is produced.
- **Pre/post separation**: the proposal-only bridge never dispatches or
  synthesizes `AfterDamage`. The post event belongs to the native post-commit
  route (D-017); tests scope `SLFORGE_PRIVATE_AFTER_DAMAGE` so an ambient value
  cannot enable it during a pre-damage test.
- **Identity**: the ingress maps host combatant fields with
  `HostCombatantIdentity.FromHost(connectionId, playerId, netId, incarnation)`.
  Durable fields (player id / net id / incarnation) hash in a durable domain and
  are preferred; a non-zero incarnation changes the identity; a connection id
  is used only as a separate-domain fallback when all durable fields are zero;
  an absent attacker is `EntityId.None`.
- **Registration surfaces**: `ProposalOnlyBeforeDamageBridge.Register` logs a
  NextGen handler with its owner and source, and `HandlerInventory` /
  `HandlerCount` include both NextGen rows and the host's single `legacy-compat`
  row. The production host creates the bridge and registers `legacy-compat` at
  startup when the flag is `"1"`; a failure there falls back to direct legacy
  handling (fail-closed) with a diagnostic, so ON never activates without the
  legacy row.

**Build/security note:** the `Host.Game` ProjectReference means
`SLForge.NextGen.Tests` transitively builds/depends on
`SLForge.Host.Game -> Host.Loader/Host.Packages/SDK` (unsafe host code), and
Q-02 may need to restore their packages. The test harness is no longer a
zero-dependency executable in the transitive sense; `Host.Game` must build
first. The harness still has no xUnit/mock dependencies.

## Differential fixture tests

`Differential/DifferentialFixtureTests.cs` (1 test) is the C# consumer of the
language-neutral fixtures under
`tools/slforge-nextgen/differential/fixtures/` (26 fixtures at this time),
using the same format as the Rust runner (`tools/slforge-nextgen/differential`
README). It parses every `.fixture` file from the checked-out source tree
(located through `TestPaths`) and executes it against the real `EventBus` and
`DamagePipeline` with `FakeDamageWorld`. It compares only documented observable
fields: status, `isSuccess`, error code, the **exact** `errorDetail` map,
outcome fields, handler/fault traces including sequence numbers, and final
world state/counters. It never generates expectations from the implementation
and never edits fixtures. Missing fixture directory fails loudly; a missing
required field fails. The fixture list is dynamic, so the test consumes newly
landed fixtures without a code change. Out-of-scope cases (D1/D2/D8: owner
thread, reentrancy, `PostDispatchTruncated`, dispatch-time revocation) stay in
the dedicated runtime suites.

Stage 3 fixture extensions used by the seven post-commit fixtures:

- A post handler action may be `capture` (record the actual `AfterDamageArgs` the
  pipeline dispatched), `panic` or `none`; actions combine with `;` in order
  (`capture;panic` captures then throws). A fixture with no post event cannot
  capture, because the capture handler never runs unless the pipeline commits.
- `[expected]` may assert `post.count` (the number of invocations of a capture
  handler) and the last captured snapshot's `post.damageId`, `post.victim`,
  `post.attacker`, `post.originalAmount`, `post.appliedAmount`,
  `post.damageType`, `post.victimRevision` and `post.killed`. The capture is the
  real pipeline output, never a value synthesized by the test. When any other
  `post.*` key is present, `post.count` is required; when `post.count` is `0`,
  no other `post.*` key may be present. Unknown `post.*` keys fail the fixture.
- `[hook] beforeApply = advanceGeneration` advances the victim's generation on
  the in-memory world just before apply, so a commit whose generation no longer
  matches must fail and produce no post event (it is not a commit).

The seven Stage 3 fixtures are: `post-fields-after-pre-adjust`,
`post-fields-explicit-pins`, `post-fields-kill-clamp`,
`generation-commit-mismatch`, `no-post-after-cancel`,
`no-post-after-failed-commit` and `no-post-on-validation-failure`.

## Commands (executed; retained as reference)

Run from the repository root, in this order. These are the exact entries in
[BUILD-QUEUE.md](BUILD-QUEUE.md); execution results and evidence names are there
and in [ACCEPTANCE.md](ACCEPTANCE.md).

### Q-01 — static checks (already run; lightweight, not a build)

```powershell
python -I tools/slforge-nextgen/validate_contracts.py
powershell -NoProfile -ExecutionPolicy Bypass -File tools/slforge-nextgen/validate.ps1
```

`validate.ps1` is Windows PowerShell 5.1 compatible, invokes the Python contract
validator when present, checks namespaces/naming (source-generated `*.g.cs` is
exempt), zero-dependency project references, forbidden markers, UTF-8, test
inventory and coverage markers, and writes
`tools/slforge-nextgen/validation-report.txt`. It never invokes `dotnet` or
`cargo`.

### Q-02 — C# build

```powershell
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
# if restore is needed (network or package cache required):
dotnet restore slforge/nextgen/SLForge.NextGen.sln
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
```

The tests project now references `SLForge.Host.Game`, so a Q-02 build
transitively builds `Host.Game` -> `Host.Loader`/`Host.Packages`/the plugin SDK
(unsafe host code) and may need their packages restored. `SLForge.Testing` is a
solution member and is also referenced by the tests project. This is a test-only
dependency, not a runtime dependency of `SLForge.NextGen.Runtime`.

### Q-03 — C# vertical-slice tests

```powershell
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
# narrow runs:
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --filter DamagePipeline
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --list
```

Executed: both OS runs printed `PASS` lines, a `TOTAL` summary and
`ACCOUNTING: discovered=141 executed=141 passed=141 failed=0 skipped=0
(accounting: OK)`; they exited `0`. The 141 count equals the `--list` output and
the `validate.ps1` static inventory at the Stage 3 accepted tree `6a608dae`.
This is historical evidence for that tree, not the 162-test current tree. If a
future run's count is lower than the current static inventory, or `ACCOUNTING`
reports a mismatch or a non-zero skip, investigate static test classes, offline
fixture discovery or the runner's discovery/execution set before calling the run
passed.

### Q-04 — Rust contract and runtime tests

```powershell
cargo test -p slforge-nextgen-contracts
cargo test -p slforge-nextgen-runtime
```

The Rust mirror of the damage slice lives in
`crates/slforge-nextgen-runtime/tests/damage_slice.rs` (target:
`slforge-nextgen-runtime`). It is independent behavioural evidence, not a
substitute for the C# suite. Run Rust separately from C# to limit resource use
and avoid concurrent compiler workloads.

### Q-06 — review and acceptance

Q-02..Q-05 attached their evidence and the independent Q-06 review returned PASS
for the bounded scope; acceptance moved to **ACCEPTED — bounded**. The Linux Q-05
witness, production plugin registration, multi-plugin ON, game-client launch and
full workspace suite are NOT RUN. See [BUILD-QUEUE.md](BUILD-QUEUE.md).

## Acceptance mapping

Reference labels used in test annotations:

- **AC-PRE-01** owner-thread admission.
- **AC-PRE-02** veto/cancel leaves state unchanged and raises no post event;
  approved modifications commit.
- **AC-PRE-03** stale, missing, dead, invalid-final-proposal and revision
  preconditions are rejected with a typed result and no write.
- **AC-PRE-04** handlers see a detached snapshot; neither the request nor live
  state can be mutated through it.
- **AC-PRE-05** a handler exception rolls back its own staged change, is
  isolated, and dispatch continues; callback re-entrancy is bounded.
- **AC-PRE-06** each handler is invoked **exactly once**, in deterministic
  order (priority, plugin/generation, sequence), independent of subscription
  order; unload removes subscriptions/timers; command replay is idempotent.
- **AC-POST-01** `AfterDamage` fires exactly once, only after a commit, and
  never for cancelled/rejected work.
- **AC-POST-02** the post payload is read-only; a mutation attempt cannot alter
  it.
- **AC-POST-03** the post payload exposes the committed snapshot, not the live
  request/state.
- **AC-POST-04** post handlers run synchronously in deterministic order and a
  post-handler fault is isolated without undoing the commit.
- **AC-POST-05** stale generation/slot reuse, stale round epoch and revision
  mismatch are rejected (including at commit) without a post event.

The acceptance definitions themselves are owned by the reviewers' acceptance
record; the labels are used consistently across test annotations and this
document.

### Scenario → test matrix

All rows were executed in Q-03 (Windows and Linux) and passed; see
`ACCEPTANCE.md` for the run-level evidence.

| Area | Test (class file) | AC |
|---|---|---|
| Positive commit + post | `PositiveDamage_CommitsOnce_ThenPostsCommittedSnapshotSynchronously` (`DamagePipelineTests.cs`) | PRE-01/02, POST-01/03/04 |
| Amount/type modification | `AmountModification_FinalAmountAndTypeAreCommitted_RequestIsNotMutated` (`DamagePipelineTests.cs`) | PRE-02 |
| Veto: no change, no post | `NoPostForCancelled_CancellationLeavesWorldUntouched_AndRaisesNoAfterDamage` (`DamagePipelineTests.cs`); `BeforeDispatch_StickyCancel_FirstReasonWins_LaterHandlersCannotClear` (`EventDispatchTests.cs`) | PRE-02, POST-01 |
| Sticky cancel | `StickyCancel_FirstReasonWins_EvenWhenALaterHandlerRequestedAnother` (`DamagePipelineTests.cs`) | PRE-02 |
| Handler throw: rollback + isolation | `Rollback_And_ExceptionIsolation_FaultingHandlerRevertsAmountTypeAndCancel_OthersContinue` (`DamagePipelineTests.cs`); `BeforeDispatch_ThrowingHandler_RollsBackChangesAndCancel_OthersContinue` (`EventDispatchTests.cs`) | PRE-05 |
| Post fault isolation | `ExceptionIsolation_AfterHandlerFault_DoesNotUndoCommit_AndRemainingPostHandlersRun` (`DamagePipelineTests.cs`); `AfterDispatch_HandlersRunSynchronouslyAndFaultIsIsolated` (`EventDispatchTests.cs`) | POST-04 |
| Invalid final amount | `InvalidFinalAmount_IsTypedValidationFailure_NoCommitAndNoPost` (`DamagePipelineTests.cs`) | PRE-03 |
| Invalid final type | `InvalidFinalDamageType_IsTypedValidationFailure_NoCommitAndNoPost` (`DamagePipelineTests.cs`) | PRE-03 |
| Off-owner call | `OwnerThread_OffOwnerApplyDamage_IsRejectedBeforeAnyReadOrHandler` (`DamagePipelineTests.cs`); four `OwnerThreadTests.cs` cases; `EventBus_WithOwnerThreadGuard_RejectsForeignThreadDispatch` (`EventDispatchTests.cs`); `CommandProcessor_OffOwnerThread_IsTypedRejection_HandlerNotInvoked` (`CommandIdempotencyTests.cs`) | PRE-01 |
| Deterministic order (both phases) | `DeterministicOrder_IsIndependentOfSubscriptionOrder_ForBothPhases` (`DamagePipelineTests.cs`); `BeforeDispatch_OrderIsPriorityThenPluginThenGenerationThenSequence`, `BeforeDispatch_OrderIsIndependentOfSubscriptionOrder`, `BeforeDispatch_EachHandlerInvokedExactlyOncePerDispatch`, `AfterDispatch_OrderIsDeterministic_PriorityThenPluginThenGeneration` (`EventDispatchTests.cs`) | PRE-06, POST-04 |
| Detached snapshot | `DetachedSnapshot_HandlersNeverSeeOrMutateTheLiveRequestOrLaterSnapshots` (`DamagePipelineTests.cs`) | PRE-04, POST-03 |
| Re-entrant commit bound | `CallbackDepth_ReentrantApplyDamage_IsBounded_AndTheRefusedCallCommitsNothing` (`DamagePipelineTests.cs`) | PRE-05 |
| Stale generation / reused slot | `StaleEntity_ReusedGenerationAtAdmission_IsRejected_NoHandlersNoPostNoWrite`, `StaleEntity_ReusedAtCommit_WorldRejectsAuthoritatively_NoPost` (`DamageRevisionTests.cs`) | POST-05 |
| Slot reused during dispatch | `StaleEntity_SlotReusedDuringPreDispatch_IsRejectedByValidation_NoCommitNoPost` (`DamageRevisionTests.cs`) | PRE-03 |
| Revision mismatch (explicit precondition) | `RevisionMismatch_ExplicitPrecondition_RejectedBeforeHandlers_NoPost` (`DamageRevisionTests.cs`) | PRE-01/03 |
| Revision changed during pre-dispatch | `RevisionMismatch_ConcurrentWriterDuringPreDispatch_IsRejectedBeforeWorldCall_NoPost` (`DamageRevisionTests.cs`) | PRE-03 |
| Revision changed just before commit | `RevisionMismatch_ExternalWriterJustBeforeCommit_WorldRejectsAuthoritatively_NoPost` (`DamageRevisionTests.cs`) | POST-05 |
| Unknown victim | `NotFound_UnknownVictim_IsRejectedAtAdmission_NoHandlersNoPost` (`DamageRevisionTests.cs`) | PRE-03 |
| Dead victim | `VictimDead_IsRejectedAtAdmission_NoHandlersNoPostNoWrite` (`DamageRevisionTests.cs`) | PRE-03 |
| Zero amount | `ZeroAmount_IsValid_CommitsRevisionedNoOp_AndRaisesPost` (`DamageRevisionTests.cs`) | PRE-03, POST-01 |
| Request ended round (explicit epoch) | `RoundEpoch_RequestForAnEndedRound_IsRejectedAsStale_NoPost` (`DamagePipelineTests.cs`) | POST-05 |
| Round changed during dispatch (explicit epoch) | `RoundEpoch_EndedBetweenAdmissionAndCommit_IsRejectedAndNotCommitted` (`DamagePipelineTests.cs`) | POST-05 |
| Round changed during dispatch (epoch pinned at admission; caller omits epoch) | `RoundEpoch_AdvancedByPreHandler_WithNoCallerEpoch_IsRejectedAsStale_NoCommitNoPost` (`DamagePipelineTests.cs`) | POST-05 |
| Post payload immutability | `AfterDamageImmutable_HasNoWritableMember_AndReflectiveWriteAttemptCannotChangeTheSnapshot`, `AfterDamageImmutable_OutcomeCollectionsCannotBeMutatedByCallers` (`DamageImmutabilityTests.cs`) | POST-02, POST-03 |
| Unload removes subscriptions/timers | `Unload_LeaseRegistry_RevokesSubscriptionsAndTimers_NoHandlerOrTimerRuns`, `Unload_DisposedLease_RevokesOnce_AndLeavesRegistryConsistent`, `Unload_LeaseRegisteredAfterRevoke_IsRevokedImmediately`, `Unload_RevokeActionException_IsRecordedAndRemainingLeasesStillRevoked`, `Unload_Generation_AutoRevokesBusSubscription_NoHandlerAfterUnload` (`LifecycleTests.cs`); five `Unload_*` cases in `EventDispatchTests.cs` | PRE-06 |
| Round epoch lifecycle | `RoundEpoch_EndRound_InvalidatesPreviouslyCapturedEpoch`, `RoundEpoch_BeginSession_InvalidatesOldSessionEvenAtSameRoundNumber`, `RoundEpoch_StaleEpochCanNeverBecomeCurrentAgain` (`LifecycleTests.cs`) | POST-05 |
| Game clock determinism | `GameClock_AdvanceIsDeterministic_MonotonicAndRejectsNegativeSteps` (`LifecycleTests.cs`) | support for deterministic order |
| Command idempotency | `CommandIdempotency_ReplayOfSameCommandId_HandlerRunsOnce_ReturnsCachedResult`, `CommandIdempotency_DistinctCommandIds_ApplySeparately`, `CommandIdempotency_HandlerFault_IsCached_AndNeverSilentlyReapplied`, `CommandIdempotency_NewGeneration_PurgesCacheAndRerunsSameCommandId` (`CommandIdempotencyTests.cs`); `CommandIdempotency_EndToEnd_ReplayDoesNotDamageTwice` (`DamagePipelineTests.cs`) | PRE-06, POST-01 |
| Command stale round | `CommandProcessor_StaleRound_IsRejectedWithoutHandlerInvocation` (`CommandIdempotencyTests.cs`) | POST-05 |
| Scheduler: due-tick/sequence order | `Scheduler_OrdersDueWorkByDueTick_ThenSchedulingSequence` (`DeferredSchedulerTests.cs`) | PRE-06, POST-04 |
| Scheduler: run once | `Scheduler_RunDue_ExecutesExactlyOnce_AndDoesNotRepeatACompletedOneShot` (`DeferredSchedulerTests.cs`) | PRE-06 |
| Scheduler: generation unload cancels pending | `Unload_Generation_RevokesPendingSchedulerWork_CallbackNeverRuns` (`DeferredSchedulerTests.cs`) | PRE-06 |
| Scheduler: round end vs global | `Scheduler_EndRound_InvalidatesRoundScopedWork_GlobalWorkSurvives` (`DeferredSchedulerTests.cs`) | POST-05 |
| Scheduler: cancel | `Scheduler_Cancel_PreventsExecution_OnLaterRunDue` (`DeferredSchedulerTests.cs`) | PRE-06 |
| Scheduler: repeating re-arm/cancel | `Scheduler_Repeating_RearmsAfterRun_WithoutCatchUpBurst_AndStopsOnCancel` (`DeferredSchedulerTests.cs`) | PRE-06 |
| Scheduler: callback fault isolation | `Scheduler_CallbackFault_IsIsolated_AndRemainingDueWorkStillRuns` (`DeferredSchedulerTests.cs`) | POST-04 |
| Scheduler: throwing token validator | `Scheduler_ThrowingTokenValidator_IsIsolated_AsInvalidTokenFault_AndLeaseIsReleased` (`DeferredSchedulerTests.cs`) | PRE-06 |
| Scheduler: false token validator | `Scheduler_FalseTokenValidator_RejectsWithoutFault_AndReleasesLease` (`DeferredSchedulerTests.cs`) | PRE-06 |
| Post-dispatch truncation at depth 33 | `AC-POST-04 AfterDamage_NestedDispatchAtDepth33_IsTruncated_NoHandlerNoFault_AndDepthUnwinds`, `AC-POST-04 AfterDamage_HandlerFaultInsideNestedDispatch_IsIsolated_WhileDepthUnwinds` (`PostDispatchDepthTests.cs`) | POST-04 |
| Pipeline boundary | `Boundary_PipelinePostDepth_AtMostEqualsAdmittedPreDepth_SoFlagIsUnreachableFromOneApply` (`PostDispatchDepthTests.cs`) | POST-04 — documents that `PostDispatchTruncated` is **not** reachable from one `ApplyDamage`; direct bus overflow is the reachable case |
| World-authoritative commit | `WorldAuthoritative_CommitResult_IsReportedVerbatim_NotRecomputedFromRequest`, `LethalOverkill_UsesWorldClamp_AndRaisesPostOnce_ThenDeadVictimCannotBeHitAgain` (`WorldAuthorityTests.cs`) | POST-03/05 |
| Greenfield host bridge, flag OFF | `HostBridge_Off_LegacyDamageSubscriberStillRuns_AndNoNextGenBridgeExists` (`HostBridgeTests.cs`) | host wiring |
| Greenfield host bridge, flag ON | `HostBridge_On_NextGenHandlerAndLegacySubscriberBothRunOnce_NoAfterDamage`, `HostBridge_On_HandlerVeto_StaysSticky_AndLegacyStillObservesTheEvent`, `HostBridge_On_InvalidNextGenAmount_FallsBackToSeed_StillRunsLegacy_AndIsRecorded`, `HostBridge_On_ZeroNextGenHandlers_StillReachesLegacy_AndSeedCancellationStaysSticky`, `HostBridge_IdentityMapping_UsesDurableFields_IncarnationSeparates_AndAbsentAttackerIsNone` (`HostBridgeTests.cs`) | PRE-01/02/03, POST-01; D-017 host wiring |
| BeforeDamage proposal bridge | six `Bridge_*` tests (`BeforeDamageBridgeTests.cs`): seed cancellation, sentinel/zero pass-through, fault isolation, depth overflow, invalid amount, revoked owner | PRE-02/03/05/06 |
| SLForge.Testing deterministic harness | three `Testing_Harness_*` tests (`SlForgeTestingHarnessTests.cs`) | support for PRE-06 |
| Differential fixtures, C# consumer | `Differential_CSharpPipeline_MatchesEveryLanguageNeutralFixture` (`Differential/DifferentialFixtureTests.cs`) | differential evidence against the shared fixtures, including seven post-commit capture/no-post fixtures |
| Runner accounting | `Accounting_FullExecution_IsSuccess`, `Accounting_DiscoveredButNotExecuted_IsFailureWithSkipCount`, `Accounting_ZeroDiscovered_IsFailure`, `Accounting_FailedTest_IsFailure`, `Accounting_ExecutedBeyondDiscovered_IsInconsistent` (`RunnerAccountingTests.cs`) | evidence integrity: discovered-vs-executed accounting, skip reporting and non-zero exit |
| Discovery guard self-test | `tools/slforge-nextgen/test-discovery-guard.ps1 -SelfTest` (run by `validate.ps1`; not a `[Test]`) | evidence integrity: an undiscoverable `[Test]` is rejected; bad fixtures fail, good fixture passes, temp files removed |
| Scheduler: per-tick budget semantics | eight `Scheduler_*` tests (`SchedulerBudgetTests.cs`): zero-delay self-rescheduling chain bounded and lossless, new zero-delay work does not overtake queued work, carry-over before later due work, tombstones count, repeating entries count and re-arm before callback, default 1024/unbounded legacy, per-tick budget shared/reset, non-positive rejected and raising mid-tick | POST-04, PRE-06; D-018 |
| Scheduler: budget load scenarios | `SchedulerLoad_MixedDueTicksAndGenerations_DrainInDueThenSequenceOrder_WithinBudget`, `SchedulerLoad_RepeatingIntervalsAcrossGenerations_RunOnEveryIntervalWithinBudget`, `SchedulerLoad_ManyZeroDelayRequeues_AreBoundedPerTick_AndAllCompleteWithoutLoss`, `SchedulerLoad_BudgetExhausted_RunNextDueSharesTheTickBudget_AdvanceFrameResumes` (`SchedulerLoadTests.cs`) | POST-04, PRE-06; D-018 breadth |
| Lifecycle: global tasks | four `Unload_*Global*` tests (`LifecycleGlobalTaskTests.cs`) | PRE-06, POST-05 |
| Lifecycle: identity reuse | seven `IdentityReuse_*` tests (`LifecycleIdentityReuseTests.cs`) | PRE-01, POST-05; mapping limits |
| AfterDamage ingress (dispatcher) | `AfterDamageIngress_CommittedCallback_RunsPostHandlerOnceWithNativeSnapshot`, `AfterDamageIngress_RepeatedDamageId_IsSuppressed_AndHandlerDoesNotRunAgain`, `AfterDamageIngress_DistinctDamageIds_EachDispatchOnce_NoDoubleDelivery`, `AfterDamageIngress_HandlerFault_IsIsolated_CommitFinal_AndLaterHandlersStillRun`, `AfterDamageIngress_NoDispatchFromBeforeDamage_OnlyTheCommittedCallbackRaisesAfter` (`AfterDamageIngressTests.cs`) | POST-01/03/04; D-017 post ingress |
| Host post-commit E2E (real unmanaged ingress, `GameHost.ForTests` seam) | seven `HostE2E_*` tests (`HostAfterDamageE2ETests.cs`): a committed hit drives the real v2 pre ingress and real post ingress and dispatches exactly one `AfterDamage` with the same native id and authoritative snapshot; a veto and a viable pre proposal without a committed callback raise no post; a duplicate id is delivered once; a post-handler fault keeps the native commit `Ok` and later handlers run; OFF (one or both routes) and activation without the post route create no dispatcher, and the OFF legacy pre path is unchanged. Route-gating note: activation plus the `AfterDamage` route bit alone builds a dispatcher in the seam even without the `BeforeDamage` route; `GetGameEvents` hides that row and native startup refuses an explicit private-after request unless both appended callbacks exist, so it is unreachable through a valid handshake. The `SLFORGE_PRIVATE_AFTER_DAMAGE` env read itself is not exercised by the seam (routes are explicit). | POST-01/03/04/05; D-017 |
| Scheduler: nested/callback/token/dispose | `Scheduler_NestedRunDue_IsNoOp_AndCallbackScheduledWorkRunsLaterInTheSamePass`, `Scheduler_EndRoundDuringCallback_RejectsRemainingRoundWork_NewWorkTargetsNewEpoch`, `Scheduler_UnloadDuringCallback_RevokesRemainingDueWork_ReportedAsStaleGeneration`, `Scheduler_CancelByToken_SubsetMatches_AndCombiningTokensRequiresAgreement`, `Scheduler_Repeating_SelfCancelDuringCallback_StopsFutureOccurrences`, `Scheduler_Dispose_IsIdempotent_ClosesPendingWork_AndRejectsNewWork` (`DeferredSchedulerTests.cs`) | PRE-06, POST-05 |
| C#/Rust contract parity (static) | `ContractParity_*` tests (`ContractParityTests.cs`) | contract identity support |

Full list: run `--list` after build, or inspect the `[Test("...")]` attributes in
each file under `SLForge.NextGen.Tests/`.

## Rust mirror evidence

`crates/slforge-nextgen-runtime/tests/damage_slice.rs` mirrors the observable
pipeline semantics (damage commit, veto, rollback, stale/revision, pinned
round-epoch, post payload and re-entrancy). It is reviewed and executed as
Q-04. `ContractParityTests.cs` only checks that the Rust test file exists and
does not mark tests ignored; it is **not** a behavioural comparison.

## What is NOT covered

- **Runtime execution is bounded.** The C# suite (141/141 at the Stage 3 tree
  `6a608dae`) and Rust runtime suite (15/15) compiled and ran on Windows and
  Linux in the recorded execution; the 18 later C# tests in the current inventory
  are NOT RUN.
  The native ON witness is Windows-only and witness-only; end-to-end game
  behavior, Linux Q-05, multi-plugin ON and the full workspace suite remain
  uncovered.
- **C# runtime parity is a token scan, not behavioural parity.**
  `ContractParity_CSharpAndRustGeneratedViewsMatchSource` and related checks
  compare presence/identity against the contract and golden hashes. They do not
  prove the Rust runtime and C# pipeline behave identically; that claim needs
  the Rust suite (Q-04) plus review.
- **`PostDispatchTruncated` is only reachable by direct bus overflow, not from
  one `ApplyDamage`.** `PostDispatchDepthTests.cs` now directly exercises the
  depth-33 truncation and fault-isolation paths on the `EventBus`, and its
  boundary test proves that one pipeline call can never dispatch post handlers
  at depth 33 (pre-dispatch admission would have refused first). A future
  pipeline path that can trigger post truncation would need a new test; the
  flag is not claimed as reachable through the current pipeline.
- **No game/server integration.** The host bridge tests are in-process only:
  they call the real Greenfield `GameNotifications.BeforeDamage` and the real
  NextGen bridge, but they do not launch a game, server, network, loopback
  Oracle, or assert native HP/state. Under D-017 the ON path is a single managed
  pre-damage path (NextGen handlers, then the production `legacy-compat` row
  once) and the host registers that row at startup; the tests load a real SDK
  probe and prove both sides ran once. They do **not** prove in-game subscriber
  behavior for arbitrary production plugins, nor that a real native hit lands.
- **Managed tests do not execute the native commit.** The `AfterDamage` ingress tests
  supply the native post callback's fields (applied amount, post-commit
  revision, killed flag) and drive the production dispatcher. The host E2E
  (`HostAfterDamageE2ETests.cs`) goes further: through the internal
  `GameHost.ForTests(routes, activateNextGen)` seam and a real managed owner
  session (`BeginStart`/`CompleteStart`, bound cost sink), it calls the real
  unmanaged `GameIngress.BeforeDamageWithId` and `GameIngress.AfterDamage`
  function pointers, including token, route, validation and owner-depth checks,
  and the production host callback (`NextGenBeforeDamage` → `AfterDamage`).
  It still does **not** perform a native health write or verify native HP: the
  test declares the commit boundary by calling the post ingress with the
  applied amount, post-commit revision and killed flag it would have computed.
  That boundary is explicit: no managed test synthesizes a post event from the
  before-damage bridge, and no managed test drives a live entity's HP. The
  separate Q-05 native ON witness did apply a real native commit (100→95) on
  Windows, with witness-only reflection registration; it is not a managed-test
  claim and not a production plugin-registration claim.
- **The `SLFORGE_PRIVATE_AFTER_DAMAGE` env read is not managed-host-test-covered.**
  The public `GameHost` constructor has `Routes=None`, and the test seam passes
  routes explicitly, so the env-gated activation path in `WithNativeReads` is not
  executed by the managed tests. The Q-05 native witness exercised the flags in
  its native scenario. Route/activation gating, `AfterDamage` without a
  dispatcher, and the OFF pre path are tested directly.
- **`AllowUnsafeBlocks` in the test project** exists only for the host E2E
  function-pointer calls (`GameIngress` and the managed cost sink callback). It
  is test-project configuration, not production code; the rest of the suite
  stays managed. The Q-02/Q-03 build and run confirmed the unsafe callback
  signature and the `GameHost.ForTests` seam compile and execute together.
- **Host bridge tests depend on host internals.** They rely on
  `InternalsVisibleTo` for `SLForge.NextGen.Tests`, on
  `ManagedNotificationSession.Bind`, and on collectible-ALC loading of a probe
  plugin. Q-03 proved those assumptions at runtime (141/141 tests at
  `6a608dae`). Q-05
  additionally used a reflection registration seam for the native witness; that
  is witness-only.
- **Differential fixtures were executed.** 26 fixtures are on disk and the C#
  counterpart reads all of them; the Rust runner (`differential.rs`) and the C#
  test both passed in Q-03/Q-04. The fixtures deliberately exclude owner-thread,
  reentrancy, `PostDispatchTruncated` and dispatch-time revocation (README
  D1/D2/D8); those remain covered only by the runtime suites.
- **Scheduler load scenarios are deterministic, not a stress measurement.** The
  budget/load tests use many handles, generations, mixed due ticks and
  zero-delay requeue chains on the virtual clock to prove bounded work, order
  and no loss. They are in-memory and single-threaded; no throughput, latency or
  sustained contention claim follows from them.
- **No multi-thread contention or stress test.** Owner-thread rejection is
  exercised by calling from a foreign thread; there is no sustained concurrent
  load, race or performance test.
- **No code-coverage measurement or mutation testing.** The matrix is a
  source-level mapping, not measured line coverage.

## Real-semantics audit (fakes vs production types)

This audit classifies what the tests actually execute. It is a source-level
review; Q-03 is still required to prove it at runtime.

- **Production types exercised directly:** `EventBus`, `DamagePipeline`,
  `ProposalOnlyBeforeDamageBridge`, `NextGenAfterDamageDispatcher`,
  `HostCombatantIdentity`, the Greenfield
  `GameHost`/`GameNotifications`/`PlayerNotifications` ingress path,
  `GameClock`/`DeferredScheduler`/`RoundEpochSource`, command processing, and
  the lease/subscription lifecycle. The bridge, ingress and post-dispatch tests
  use the real host/runtime types (only the notification binding and the
  failure/cost callbacks are supplied by the test), not hand-rolled stand-ins.
  The scheduler load tests use the real `DeferredScheduler`, budget and virtual
  clock, not a simulated scheduler.
- **Deliberate test doubles:** `FakeDamageWorld` implements the `IDamageWorld`
  contract in memory and models the documented generation/revision/epoch/alive
  checks itself; it is a world adapter, not the production game world. The
  `ScriptedWorld` in `WorldAuthorityTests` is a private double that returns a
  chosen authoritative result, used specifically to prove the pipeline reports
  the world's result verbatim. Legacy plugin tests use a real `Plugin` subclass
  in a collectible load context.
- **Gaps that remain fake-only:** no test drives a live game entity's HP, no
  test exercises the production `IDamageWorld` adapter (none is wired in this
  slice), and no test uses the real Greenfield world. Owner-thread rejection is
  tested with a real foreign thread, but not under sustained contention. The
  differential tests are the first cross-language oracle, but they run against
  the same in-memory world model in both languages and are not yet executed.

## Reporting a run

Attach to the review/acceptance record:

1. OS and .NET SDK version (`dotnet --version`), exact command and commit SHA.
2. The runner's full `PASS`/`FAIL` lines and summary (actual counts), and the
   process exit code.
3. Rust `cargo test` output and counts for both crates.
4. Any skipped, filtered or missing tests, reported separately from PASS.
5. Any change to the test inventory noted against this document.
