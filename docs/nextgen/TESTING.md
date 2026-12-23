# SLForge NextGen — Testing Guide

> **Status: PREPARED, NOT EXECUTED.** Every test listed here is written and
> statically validated for presence, but **no build and no test run has been
> performed** for this tree. The evidence entries in
> [BUILD-QUEUE.md](BUILD-QUEUE.md) remain PENDING. Do not quote any item below as
> PASS until the queued commands have actually run and their output is attached
> to the review record.

This guide covers the C# damage-slice test harness, the Rust mirror tests, the
static validators, the acceptance mapping, and the known coverage gaps.

## Harness

`slforge/nextgen/SLForge.NextGen.Tests` is a console program, not a
`dotnet test` project. The harness itself has **no direct NuGet dependencies**:
no xUnit, NUnit, MSTest or mocking package. It targets `net8.0`, references
`SLForge.NextGen.Runtime`, `SLForge.NextGen.Contracts`, the test-only
`SLForge.Testing` scaffold and the Greenfield `SLForge.Host.Game` project, and
discovers **public instance** methods marked `[Test("...")]` on non-abstract
classes by reflection.

> **Test class rule:** every test class must be a non-static, non-abstract class
> with `public void` test methods. The runner skips types that are abstract
> (a C# `static class` is abstract) and only binds public instance methods, so a
> `static` test class would be **silently not discovered**. A run whose `--list`
> count is lower than the `validate.ps1` static count must be treated as a
> failure, not as a passing subset.

- Execution order is deterministic: test types by full name (ordinal), methods
  by name (ordinal). Subscription/load order is therefore never implied by the
  order tests run in.
- `--filter <substring>` runs only tests whose display name contains the
  substring; `--list` prints the inventory; `--help` prints usage.
- Exit code `0` only when at least one test ran and all passed. Any failure, an
  empty selection, no discovered tests, or an unknown argument returns non-zero
  (`1` for test failure, `2` for a bad argument).
- Each failure reports the causing test and the assertion message. Handler
  exceptions are isolated by the event bus, so tests capture handler-observed
  values and assert them outside the handler; a test failure inside a handler
  cannot be silently swallowed.

Supporting files: `TestFramework.cs` (attribute, `Assert`, discovery, runner),
`Program.cs` (CLI/exit codes), `TestPaths.cs` (repo-root resolution),
`FakeDamageWorld.cs` (in-memory `IDamageWorld` with revision, generation, round
and counter state used by the pipeline tests).

Current static inventory (also checked by `validate.ps1`): **100 `[Test]`
methods across 19 C# test files** in the tests project (18 top-level files plus
`Differential/DifferentialFixtureTests.cs`). That is the Stage 1 baseline of 72
plus 28 tests added during Stage 2. All 100 are public instance methods on
non-abstract classes and are therefore discoverable by the runner; the
`--list` count from a real Q-03 run must equal 100 before this inventory is
treated as executed evidence.

## Test-support scaffold (`SLForge.Testing`)

`slforge/nextgen/SLForge.Testing` is a **test-support only** project (a member of
`SLForge.NextGen.sln` and referenced by the tests project). It owns no production
policy and changes no runtime behaviour.

- `VirtualGameClock` wraps the runtime `GameClock`/`IGameClock` and lets a test
  set/advance the virtual time without sleeping.
- `SchedulerHarness` wraps `DeferredScheduler` over that clock for deterministic
  due-order/repeat/cancel tests (`SlForgeTestingHarnessTests.cs`, 3 tests).
- It is marked SCAFFOLD/UNBUILT/UNRUN in its own README until Q-02/Q-03 run.

## Host bridge tests and identity mapping

`HostBridgeTests.cs` (6 tests) and `BeforeDamageBridgeTests.cs` (6 tests) cover
the real Greenfield ingress (`GameNotifications.BeforeDamage`) and the
`ProposalOnlyBeforeDamageBridge` in-process. They are **not** a game/server
integration and do not assert native HP; they prove the wiring contract:

- **Flag OFF** (`SLFORGE_NEXTGEN_BEFORE_DAMAGE` unset or not `"1"`): no NextGen
  bridge exists and the legacy SDK `Events.Player.Hurting` subscriber runs as
  before (a legacy probe rewrites the damage amount).
- **Flag ON**: only the NextGen bridge runs; the legacy subscriber is skipped.
  A valid proposal applies once through the bridge, with no `AfterDamage`
  dispatch from the bridge itself. A NextGen veto returns the seed cancelled.
- **ON + zero handlers**: the native seed amount and its cancellation state pass
  through unchanged exactly once; the legacy subscriber is still skipped.
- **Failures**: invalid handler amount, depth overflow and similar failures
  return a typed status with the seed unchanged; the host ingress surfaces a
  `ValidationFailed`/`CallbackDepthExceeded` failure and records an
  `"nextgen-before-damage"` failure operation instead of double-dispatching.
- **Identity**: the ingress maps host combatant fields with
  `HostCombatantIdentity.FromHost(connectionId, playerId, netId, incarnation)`.
  Durable fields (player id / net id / incarnation) hash in a durable domain and
  are preferred; a non-zero incarnation changes the identity; a connection id
  is used only as a separate-domain fallback when all durable fields are zero;
  an absent attacker is `EntityId.None`.
- **No production code registers NextGen handlers yet.** Flag ON is therefore a
  test/preview path: it skips legacy handlers while the bridge has no handlers
  and preserves the native seed once. Do not enable the flag operationally.

**Build/security note:** the `Host.Game` ProjectReference means
`SLForge.NextGen.Tests` transitively builds/depends on
`SLForge.Host.Game -> Host.Loader/Host.Packages/SDK` (unsafe host code), and
Q-02 may need to restore their packages. The test harness is no longer a
zero-dependency executable in the transitive sense; `Host.Game` must build
first. The harness still has no xUnit/mock dependencies.

## Differential fixture tests

`Differential/DifferentialFixtureTests.cs` (1 test) is the C# consumer of the
language-neutral fixtures under
`tools/slforge-nextgen/differential/fixtures/` (19 fixtures at this time),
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

## Commands (deferred — do not run while the build queue is closed)

Run from the repository root, in this order, when the queue is opened. These are
the exact entries in [BUILD-QUEUE.md](BUILD-QUEUE.md).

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
(unsafe host code) and may need their packages restored. `SLForge.Testing` is
built transitively through the tests project; it is intentionally not a
solution member. This is a test-only dependency, not a runtime dependency of
`SLForge.NextGen.Runtime`.

### Q-03 — C# vertical-slice tests

```powershell
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
# narrow runs:
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --filter DamagePipeline
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --list
```

Expected (unverified until run): runner prints `PASS`/`FAIL` lines and a
non-zero-failure summary, exits `0`, and reports the full discovered count.
The count currently expected is **100**; it must equal the `--list` output and
the `validate.ps1` static inventory. Record the printed counts and exit code in
the review/acceptance record. If the count is lower, investigate static test
classes / offline fixture discovery before calling the run passed.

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

Only after Q-02..Q-05 have attached evidence may acceptance move from PENDING to
ACCEPTED. See [BUILD-QUEUE.md](BUILD-QUEUE.md).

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

All rows are **UNRUN** (pending Q-02/Q-03).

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
| Greenfield host bridge, flag ON | `HostBridge_On_NextGenHandlerRunsOnce_LegacySubscriberSkipped_NoAfterDamage`, `HostBridge_On_HandlerVeto_ReturnsCancelled_AndLegacySubscriberStaysSkipped`, `HostBridge_On_InvalidHandlerAmount_FailsIngress_SeedUnchanged_AndIsRecorded`, `HostBridge_On_ZeroNextGenHandlers_PreservesSeedAndCancellation_WhileLegacySubscriberIsSkipped`, `HostBridge_IdentityMapping_UsesDurableFields_IncarnationSeparates_AndAbsentAttackerIsNone` (`HostBridgeTests.cs`) | PRE-01/02/03; host wiring |
| BeforeDamage proposal bridge | six `Bridge_*` tests (`BeforeDamageBridgeTests.cs`): seed cancellation, sentinel/zero pass-through, fault isolation, depth overflow, invalid amount, revoked owner | PRE-02/03/05/06 |
| SLForge.Testing deterministic harness | three `Testing_Harness_*` tests (`SlForgeTestingHarnessTests.cs`) | support for PRE-06 |
| Differential fixtures, C# consumer | `Differential_CSharpPipeline_MatchesEveryLanguageNeutralFixture` (`Differential/DifferentialFixtureTests.cs`) | differential evidence against the shared fixtures |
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

- **No runtime execution yet.** No C# or Rust test has been compiled or run.
  API names in tests were read from the source tree; the compiler may still
  reveal overload or nullable issues. The first Q-03 run is the first execution
  evidence.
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
  Oracle, or assert native HP/state. There is **no production code registering
  NextGen handlers yet**, so flag ON is a test/preview path that skips legacy
  handlers; legacy/subscription semantics inside the actual game are not
  exercised. No in-game double-dispatch/double-damage scenario is claimed.
- **Host bridge tests depend on host internals.** They rely on
  `InternalsVisibleTo` for `SLForge.NextGen.Tests`, on
  `ManagedNotificationSession.Bind`, and on collectible-ALC loading of a probe
  plugin. Q-03 must prove those assumptions at runtime; until then the tests are
  prepared, not evidence.
- **Differential fixtures are prepared, not executed.** 19 fixtures are on disk
  and the C# counterpart reads all of them; the Rust runner (`differential.rs`)
  and the C# test are both unrun. The fixtures deliberately exclude owner-thread,
  reentrancy, `PostDispatchTruncated` and dispatch-time revocation (README
  D1/D2/D8); those remain covered only by the runtime suites.
- **No multi-thread contention or stress test.** Owner-thread rejection is
  exercised by calling from a foreign thread; there is no sustained concurrent
  load, race or performance test.
- **No code-coverage measurement or mutation testing.** The matrix is a
  source-level mapping, not measured line coverage.

## Real-semantics audit (fakes vs production types)

This audit classifies what the tests actually execute. It is a source-level
review; Q-03 is still required to prove it at runtime.

- **Production types exercised directly:** `EventBus`, `DamagePipeline`,
  `ProposalOnlyBeforeDamageBridge`, `HostCombatantIdentity`, the Greenfield
  `GameHost`/`GameNotifications`/`PlayerNotifications` ingress path,
  `GameClock`/`DeferredScheduler`/`RoundEpochSource`, command processing, and
  the lease/subscription lifecycle. The bridge and ingress tests use the real
  host types (only the notification binding and the failure/cost callbacks are
  supplied by the test), not a hand-rolled stand-in for the ingress.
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
