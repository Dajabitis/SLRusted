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
`dotnet test` project. It has **no NuGet dependencies**: no xUnit, NUnit, MSTest
or mocking package. It targets `net8.0`, references `SLForge.NextGen.Runtime`
and `SLForge.NextGen.Contracts`, and discovers public static methods marked
`[Test("...")]` by reflection.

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

Current static inventory (also checked by `validate.ps1`): **72 `[Test]`
methods across 13 C# files** in the tests project (9 test classes plus 4
harness/support files).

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

### Q-03 — C# vertical-slice tests

```powershell
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release
# narrow runs:
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --filter DamagePipeline
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release -- --list
```

Expected (unverified until run): runner prints `PASS`/`FAIL` lines and a
non-zero-failure summary, exits `0`, and reports the full discovered count.
Record the printed counts and exit code in the review/acceptance record.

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
| C#/Rust contract parity (static) | five `ContractParity_*` tests (`ContractParityTests.cs`) | contract identity support |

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
- **`PostDispatchTruncated` has no direct C# test.** The re-entrancy test covers
  the depth-33 pre-dispatch refusal (no commit, no post). Post-phase truncation
  is defined on the outcome but is not exercised by a focused test; it is not
  claimed as covered.
- **No host/game integration.** Nothing wires the slice into CoreCLR/SDK ingress
  or the game loop; no game, server, network, loopback Oracle or in-game
  scenario is tested. Deferred work is driven only by the injected `GameClock`.
- **Nested `RunDue` is not tested.** The scheduler tests cover ordering,
  run-once, unload, round staleness, cancel, repeat, callback fault isolation,
  and throwing/false token validators; a nested `RunDue` call from inside a
  callback is left as a documented gap. Token matching via
  `CancelByToken`/subset filters is also not directly exercised.
- **No multi-thread contention or stress test.** Owner-thread rejection is
  exercised by calling from a foreign thread; there is no sustained concurrent
  load, race or performance test.
- **No code-coverage measurement or mutation testing.** The matrix is a
  source-level mapping, not measured line coverage.

## Reporting a run

Attach to the review/acceptance record:

1. OS and .NET SDK version (`dotnet --version`), exact command and commit SHA.
2. The runner's full `PASS`/`FAIL` lines and summary (actual counts), and the
   process exit code.
3. Rust `cargo test` output and counts for both crates.
4. Any skipped, filtered or missing tests, reported separately from PASS.
5. Any change to the test inventory noted against this document.
