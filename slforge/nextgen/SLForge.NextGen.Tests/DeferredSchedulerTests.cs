using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Deterministic deferred-work tests: due-tick/sequence ordering, single execution,
/// generation unload cancellation, round-epoch staleness, cancel and repeat
/// behaviour, and callback exception isolation. Everything is driven by an injected
/// <see cref="GameClock"/> and <see cref="RoundEpochSource"/>; there are no sleeps,
/// timers or wall-clock reads.
/// </summary>
public sealed class DeferredSchedulerTests
{
    private static (GameClock Clock, RoundEpochSource Epochs, DeferredScheduler Scheduler, PluginGeneration Generation) Create(long session = 1, long round = 0)
    {
        var clock = new GameClock(0);
        var epochs = new RoundEpochSource(session, round);
        var scheduler = new DeferredScheduler(clock, epochs);
        var generation = new PluginGeneration(GenerationId.FromValue("alpha", 1), clock);
        generation.Enable();
        return (clock, epochs, scheduler, generation);
    }

    [Test("AC-PRE-06 AC-POST-04 Scheduler_OrdersDueWorkByDueTick_ThenSchedulingSequence")]
    public void Scheduler_OrdersDueWorkByDueTick_ThenSchedulingSequence()
    {
        var (clock, _, scheduler, generation) = Create();
        var order = new List<string>();

        var handleA = scheduler.ScheduleAt(generation, 5, () => order.Add("A"), label: "A");
        var handleB = scheduler.ScheduleAt(generation, 2, () => order.Add("B"), label: "B");
        var handleC = scheduler.ScheduleAt(generation, 5, () => order.Add("C"), label: "C");
        var handleD = scheduler.ScheduleAt(generation, 5, () => order.Add("D"), label: "D");

        clock.Advance(2);
        var firstPass = scheduler.RunDue();
        Assert.Equal(1, firstPass.Executed, "only the tick-2 callback is due");
        Assert.SequenceEqual(new[] { "B" }, order, "the earliest due tick runs first");

        clock.Advance(3);
        var secondPass = scheduler.RunDue();
        Assert.Equal(3, secondPass.Executed, "the tick-5 callbacks run on the later pass");
        Assert.SequenceEqual(new[] { "B", "A", "C", "D" }, order,
            "same due tick preserves scheduling sequence: A before C before D");
        Assert.Equal(0, scheduler.PendingCount, "no work remains pending");
        Assert.True(handleA.IsCompleted && handleB.IsCompleted && handleC.IsCompleted && handleD.IsCompleted,
            "all one-shot handles completed");
        Assert.Equal(DeferredCloseReason.Completed, handleA.CloseReason!.Value, "completed handles report the Completed reason");
        Assert.Equal(-1L, secondPass.NextDueTick, "no next due tick after the pass");
    }

    [Test("Scheduler_RunDue_ExecutesExactlyOnce_AndDoesNotRepeatACompletedOneShot")]
    public void Scheduler_RunDue_ExecutesExactlyOnce_AndDoesNotRepeatACompletedOneShot()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = 0;

        var handle = scheduler.Schedule(generation, 10, () => calls++, label: "once");
        clock.Advance(5);
        var early = scheduler.RunDue();
        Assert.Equal(0, early.Executed, "work is not run before its due tick");
        Assert.Equal(1, scheduler.PendingCount, "the handle is still pending");
        Assert.True(handle.IsPending, "the handle is pending before its tick");

        clock.Advance(5);
        var due = scheduler.RunDue();
        Assert.Equal(1, due.Executed, "the due callback runs once");
        Assert.Equal(1, calls, "one callback invocation");
        Assert.True(handle.IsCompleted, "the one-shot handle is completed");
        Assert.Equal(DeferredCloseReason.Completed, handle.CloseReason!.Value, "close reason is Completed");
        Assert.Equal(0, scheduler.PendingCount, "nothing pending");

        var again = scheduler.RunDue();
        Assert.Equal(0, again.Executed, "a completed one-shot is never run again");
        Assert.Equal(1, calls, "the callback was not invoked a second time");
    }

    [Test("AC-PRE-06 Unload_Generation_RevokesPendingSchedulerWork_CallbackNeverRuns")]
    public void Unload_Generation_RevokesPendingSchedulerWork_CallbackNeverRuns()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = 0;

        var handle = scheduler.Schedule(generation, 3, () => calls++, label: "unloaded");
        Assert.Equal(1, scheduler.PendingCount, "the work is pending before unload");

        generation.Unload();
        Assert.Equal(0, scheduler.PendingCount, "unload revokes the generation's pending leases");
        Assert.False(handle.IsPending, "the handle is closed by unload");
        Assert.True(handle.IsCancelled, "the unloaded handle is cancelled");
        Assert.Equal(DeferredCloseReason.GenerationUnloaded, handle.CloseReason!.Value, "typed GenerationUnloaded reason");

        clock.Advance(10);
        var result = scheduler.RunDue();
        Assert.Equal(0, result.Executed, "an unloaded generation's work cannot execute");
        Assert.Equal(0, calls, "the callback never ran, even after its due tick");
    }

    [Test("Scheduler_CancelledAndUnloadedFutureTombstonesReleaseCallbackTargets")]
    public void Scheduler_CancelledAndUnloadedFutureTombstonesReleaseCallbackTargets()
    {
        var (clock, _, scheduler, generation) = Create();
        const long due = 1_000_000;
        var (cancelledHandle, cancelledTarget) = ScheduleTrackedTarget(scheduler, generation, due);
        var (unloadedHandle, unloadedTarget) = ScheduleTrackedTarget(scheduler, generation, due);

        CollectCallbackTargets();
        Assert.True(cancelledTarget.IsAlive && unloadedTarget.IsAlive,
            "pending work must retain its callback target before cancellation");
        Assert.True(cancelledHandle.Cancel(), "the first pending callback was explicitly cancelled");
        generation.Unload();
        Assert.Equal(0, scheduler.PendingCount, "unload closes the second pending callback");
        Assert.Equal(DeferredCloseReason.Cancelled, cancelledHandle.CloseReason!.Value, "explicit cancellation reason unchanged");
        Assert.Equal(DeferredCloseReason.GenerationUnloaded, unloadedHandle.CloseReason!.Value, "generation unload reason unchanged");

        // The queue still contains future tombstones. Keep the scheduler and handles
        // alive while proving they no longer root the retired plugin callback targets.
        CollectCallbackTargets();
        Assert.False(cancelledTarget.IsAlive, "cancelled future work must release its callback target before due tick");
        Assert.False(unloadedTarget.IsAlive, "unloaded future work must release its callback target before due tick");
        GC.KeepAlive(cancelledHandle);
        GC.KeepAlive(unloadedHandle);

        clock.Advance(due);
        var result = scheduler.RunDue();
        Assert.Equal(0, result.Executed, "neither retired callback may execute");
        Assert.Equal(1, result.Cancelled, "explicit cancellation tombstone still contributes telemetry");
        Assert.Equal(1, result.StaleGeneration, "generation unload tombstone still contributes telemetry");
        Assert.Equal(0, result.Faults.Count, "no retired callback was invoked");
        GC.KeepAlive(scheduler);
    }

    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
    private static (DeferredHandle Handle, WeakReference Target) ScheduleTrackedTarget(
        DeferredScheduler scheduler, PluginGeneration generation, long due)
    {
        var target = new CallbackTarget();
        return (scheduler.ScheduleAt(generation, due, target.Invoke), new WeakReference(target));
    }

    private static void CollectCallbackTargets()
    {
        GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
        GC.WaitForPendingFinalizers();
        GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
    }

    private sealed class CallbackTarget
    {
        public void Invoke() => throw new InvalidOperationException("retired callback must not execute");
    }

    [Test("AC-POST-05 Scheduler_EndRound_InvalidatesRoundScopedWork_GlobalWorkSurvives")]
    public void Scheduler_EndRound_InvalidatesRoundScopedWork_GlobalWorkSurvives()
    {
        var (clock, _, scheduler, generation) = Create();
        var roundCalls = 0;
        var globalCalls = 0;

        var roundScoped = scheduler.Schedule(generation, 10, () => roundCalls++, label: "round");
        var global = scheduler.ScheduleGlobal(10, () => globalCalls++, label: "global");

        clock.Advance(10);
        scheduler.EndRound();
        var result = scheduler.RunDue();

        Assert.Equal(0, roundCalls, "work captured for the ended round never runs");
        Assert.True(roundScoped.IsCancelled, "round-scoped work is closed as stale");
        Assert.Equal(DeferredCloseReason.StaleEpoch, roundScoped.CloseReason!.Value, "typed StaleEpoch reason");
        Assert.Equal(1, result.StaleEpoch, "the pass reports one stale-epoch rejection");
        Assert.Equal(1, globalCalls, "explicitly global work survives the round change");
        Assert.Equal(1, result.Executed, "only the global callback executed");
        Assert.True(global.IsCompleted, "global work completed");
        Assert.Equal(DeferredCloseReason.Completed, global.CloseReason!.Value, "global work closed as Completed");
        Assert.Equal(0, scheduler.PendingCount, "no work remains pending");
    }

    [Test("Scheduler_Cancel_PreventsExecution_OnLaterRunDue")]
    public void Scheduler_Cancel_PreventsExecution_OnLaterRunDue()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = 0;
        var handle = scheduler.Schedule(generation, 4, () => calls++, label: "cancelled");

        Assert.True(handle.Cancel(), "the first cancel reports that it closed the handle");
        Assert.False(handle.Cancel(), "cancelling an already closed handle is a no-op");
        Assert.True(handle.IsCancelled, "the handle is cancelled");
        Assert.Equal(DeferredCloseReason.Cancelled, handle.CloseReason!.Value, "typed Cancelled reason");
        Assert.Equal(0, scheduler.PendingCount, "cancelled work is no longer pending");

        clock.Advance(4);
        var result = scheduler.RunDue();
        Assert.Equal(0, result.Executed, "a cancelled callback is not executed");
        Assert.Equal(0, calls, "the callback never ran");
    }

    [Test("Scheduler_Repeating_RearmsAfterRun_WithoutCatchUpBurst_AndStopsOnCancel")]
    public void Scheduler_Repeating_RearmsAfterRun_WithoutCatchUpBurst_AndStopsOnCancel()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = 0;

        var handle = scheduler.ScheduleRepeating(generation, intervalTicks: 5, () => calls++, label: "repeating");
        var first = scheduler.RunDue();
        Assert.Equal(1, first.Executed, "initialDelayTicks 0 makes the first occurrence due immediately");
        Assert.Equal(1, calls, "one occurrence ran");
        Assert.True(handle.IsPending, "a repeating handle stays pending");
        Assert.False(handle.IsCompleted, "a repeating handle is not completed by one run");
        Assert.Equal(5L, handle.DueTick, "the next occurrence is re-armed one interval after the run tick");

        clock.Advance(20);
        var second = scheduler.RunDue();
        Assert.Equal(1, second.Executed, "a clock jump produces one occurrence, not a catch-up burst");
        Assert.Equal(2, calls, "exactly two occurrences have run in total");
        Assert.Equal(25L, handle.DueTick, "the next occurrence is relative to the current tick, not the missed period");

        Assert.True(handle.Cancel(), "cancel closes the repeating handle");
        clock.Advance(10);
        var third = scheduler.RunDue();
        Assert.Equal(0, third.Executed, "a cancelled repeating callback does not run again");
        Assert.Equal(2, calls, "no callback after cancel");
        Assert.Equal(0, scheduler.PendingCount, "the repeating handle is no longer pending");
    }

    [Test("Scheduler_CallbackFault_IsIsolated_AndRemainingDueWorkStillRuns")]
    public void Scheduler_CallbackFault_IsIsolated_AndRemainingDueWorkStillRuns()
    {
        var (clock, _, scheduler, generation) = Create();
        var healthyCalls = 0;

        var faulty = scheduler.Schedule(generation, 5, () => throw new InvalidOperationException("scheduled callback failed"), label: "boom");
        var healthy = scheduler.Schedule(generation, 5, () => healthyCalls++, label: "healthy");

        clock.Advance(5);
        var result = scheduler.RunDue();

        Assert.Equal(1, healthyCalls, "the remaining due callback still ran after the exception");
        Assert.Equal(1, result.Executed, "only the successful callback counts as executed");
        Assert.Equal(1, result.Faults.Count, "the exception is recorded as a fault");
        Assert.Equal("boom", result.Faults[0].Label, "the fault names the scheduled label");
        Assert.Equal(faulty.Id, result.Faults[0].HandleId, "the fault identifies the handle");
        Assert.True(result.Faults[0].Exception is InvalidOperationException, "the original exception is preserved");
        Assert.True(healthy.IsCompleted, "the healthy work completed");
        Assert.Equal(DeferredCloseReason.Completed, healthy.CloseReason!.Value, "healthy work closed as Completed");
        Assert.Equal(0, scheduler.PendingCount, "the pass drained all due work despite the fault");
        Assert.False(faulty.IsPending, "the faulting one-shot is closed");
    }

    [Test("Scheduler_TokenValidatorCancellationDoesNotInvokeOrRearmRepeater")]
    public void Scheduler_TokenValidatorCancellationDoesNotInvokeOrRearmRepeater()
    {
        var (clock, _, scheduler, generation) = Create();
        var token = DeferredToken.ForPlayer(1);
        var calls = 0;
        var cancelledInValidator = 0;
        var handle = scheduler.ScheduleRepeating(generation, 5, () => calls++, token: token);
        scheduler.TokenValidator = new DelegatedTokenValidator(_ =>
        {
            cancelledInValidator = scheduler.CancelByToken(token);
            return true;
        });

        var result = scheduler.RunDue();
        Assert.Equal(1, cancelledInValidator, "the callback is still pending during its token validation");
        Assert.Equal(1, result.Cancelled, "the current due entry counts as cancelled once");
        Assert.Equal(0, result.Executed, "validation-time cancellation must prevent execution");
        Assert.Equal(0, calls, "the repeating callback has not run");
        Assert.True(handle.IsCancelled, "the repeating handle is closed");
        Assert.Equal(0, scheduler.PendingCount, "no closed repeating callback was rearmed");
        Assert.Equal(0, generation.Leases.Count, "the generation lease was released");
        clock.Advance(10);
        var later = scheduler.RunDue();
        Assert.Equal(0, later.Executed, "there is no future occurrence");
        Assert.Equal(0, later.Cancelled, "no extra tombstone was published after cancellation");
    }

    [Test("Scheduler_TokenValidatorDisposalCountsCurrentCancellation")]
    public void Scheduler_TokenValidatorDisposalCountsCurrentCancellation()
    {
        var (_, _, scheduler, generation) = Create();
        var calls = 0;
        var handle = scheduler.ScheduleRepeating(generation, 5, () => calls++, token: DeferredToken.ForPlayer(1));
        var future = scheduler.Schedule(generation, 100, () => calls++);
        scheduler.TokenValidator = new DelegatedTokenValidator(_ =>
        {
            scheduler.Dispose();
            return true;
        });

        var result = scheduler.RunDue();
        Assert.Equal(0, calls, "disposal during validation prevents admission of the current callback");
        Assert.Equal(0, result.Executed, "no disposed callback ran");
        Assert.Equal(1, result.Cancelled, "only the dequeued current entry counts as cancelled");
        Assert.Equal(DeferredCloseReason.SchedulerDisposed, handle.CloseReason!.Value, "current close reason remains disposal");
        Assert.Equal(DeferredCloseReason.SchedulerDisposed, future.CloseReason!.Value, "future entry was disposed without being dequeued");
        Assert.Equal(0, scheduler.PendingCount, "no disposed callback remains pending");
        Assert.Equal(0, generation.Leases.Count, "all leases were released");
        Assert.Equal(DeferredRunResult.Empty, scheduler.RunDue(), "disposed scheduler has no future pass");
    }

    [Test("Scheduler_ThrowingTokenValidator_IsIsolated_AsInvalidTokenFault_AndLeaseIsReleased")]
    public void Scheduler_ThrowingTokenValidator_IsIsolated_AsInvalidTokenFault_AndLeaseIsReleased()
    {
        var (clock, _, scheduler, generation) = Create();
        var tokenCalls = 0;
        var untokenedCalls = 0;

        var handle = scheduler.Schedule(generation, 5, () => tokenCalls++, token: DeferredToken.ForPlayer(1), label: "token");
        scheduler.Schedule(generation, 5, () => untokenedCalls++, label: "untokened");
        scheduler.TokenValidator = new DelegatedTokenValidator(_ => throw new InvalidOperationException("validator boom"));

        clock.Advance(5);
        var result = scheduler.RunDue(); // must not throw

        Assert.Equal(0, tokenCalls, "the rejected token-owned callback never executed");
        Assert.Equal(1, untokenedCalls, "work with an empty token is not passed to the validator and still runs");
        Assert.Equal(1, result.Executed, "only the untokened callback counts as executed");
        Assert.Equal(1, result.InvalidToken, "a throwing validator is treated as an invalid-token rejection");
        Assert.Equal(1, result.Faults.Count, "the validator exception is reported as a fault");
        Assert.Equal(handle.Id, result.Faults[0].HandleId, "the fault identifies the closed handle");
        Assert.Equal("token", result.Faults[0].Label, "the fault names the scheduled label");
        Assert.True(result.Faults[0].Exception is InvalidOperationException, "the validator exception is preserved");
        Assert.False(handle.IsPending, "the handle is closed by the rejected validation");
        Assert.Equal(DeferredCloseReason.InvalidToken, handle.CloseReason!.Value, "typed InvalidToken close reason");
        Assert.Equal(0, scheduler.PendingCount, "no pending work remains");
        Assert.Equal(0, generation.Leases.Count, "the rejected handle released its generation lease");
    }

    [Test("Scheduler_FalseTokenValidator_RejectsWithoutFault_AndReleasesLease")]
    public void Scheduler_FalseTokenValidator_RejectsWithoutFault_AndReleasesLease()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = 0;

        var handle = scheduler.Schedule(generation, 5, () => calls++, token: DeferredToken.ForPlayer(2), label: "denied");
        scheduler.TokenValidator = new DelegatedTokenValidator(_ => false);

        clock.Advance(5);
        var result = scheduler.RunDue();

        Assert.Equal(0, result.Executed, "a false validator suppresses the callback");
        Assert.Equal(0, calls, "the callback never ran");
        Assert.Equal(1, result.InvalidToken, "the rejection is counted as InvalidToken");
        Assert.Empty(result.Faults, "a plain false answer is not a fault");
        Assert.False(handle.IsPending, "the handle is closed");
        Assert.Equal(DeferredCloseReason.InvalidToken, handle.CloseReason!.Value, "typed InvalidToken close reason");
        Assert.Equal(0, scheduler.PendingCount, "no pending work remains");
        Assert.Equal(0, generation.Leases.Count, "the rejected handle released its generation lease");
    }

    [Test("Scheduler_NestedRunDue_IsNoOp_AndCallbackScheduledWorkRunsLaterInTheSamePass")]
    public void Scheduler_NestedRunDue_IsNoOp_AndCallbackScheduledWorkRunsLaterInTheSamePass()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = new List<string>();
        DeferredRunResult? nested = null;

        scheduler.Schedule(
            generation,
            5,
            () =>
            {
                calls.Add("first");
                nested = scheduler.RunDue();
                scheduler.Schedule(generation, 0, () => calls.Add("scheduled-from-callback"), label: "from-callback");
            },
            label: "first");
        scheduler.Schedule(generation, 5, () => calls.Add("second"), label: "second");

        clock.Advance(5);
        var result = scheduler.RunDue();

        Assert.SequenceEqual(
            new[] { "first", "second", "scheduled-from-callback" },
            calls,
            "the nested pass is a no-op; work scheduled from a callback is appended after already-queued work for the same tick");
        Assert.NotNull(nested, "the nested RunDue returned a result");
        Assert.Equal(0, nested!.Value.Executed, "the nested pass executed nothing");
        Assert.Equal(0, nested.Value.Faults.Count, "the nested pass recorded no faults");
        Assert.Equal(-1L, nested.Value.NextDueTick, "the nested pass reports no next due tick");
        Assert.Equal(3, result.Executed, "the outer pass ran all three callbacks");
        Assert.Equal(0, result.Faults.Count, "no faults");
        Assert.Equal(0, scheduler.PendingCount, "the outer pass drained everything");
        Assert.Equal(0, generation.Leases.Count, "all completed handles released their leases");
    }

    [Test("Scheduler_EndRoundDuringCallback_RejectsRemainingRoundWork_NewWorkTargetsNewEpoch")]
    public void Scheduler_EndRoundDuringCallback_RejectsRemainingRoundWork_NewWorkTargetsNewEpoch()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = new List<string>();
        DeferredHandle? afterEnd = null;

        scheduler.Schedule(
            generation,
            10,
            () =>
            {
                calls.Add("round-ender");
                scheduler.EndRound();
                afterEnd = scheduler.Schedule(generation, 2, () => calls.Add("new-round"), label: "new-round");
            },
            label: "round-ender");
        var stale = scheduler.Schedule(generation, 10, () => calls.Add("stale"), label: "stale");

        clock.Advance(10);
        var first = scheduler.RunDue();

        Assert.SequenceEqual(
            new[] { "round-ender" },
            calls,
            "work captured for the old epoch does not run after a callback ends the round");
        Assert.Equal(1, first.Executed, "only the round-ending callback executed");
        Assert.Equal(1, first.StaleEpoch, "the remaining old-epoch entry is reported stale");
        Assert.Equal(0, first.StaleGeneration, "the generation is still active");
        Assert.Equal(DeferredCloseReason.StaleEpoch, stale.CloseReason!.Value, "typed StaleEpoch reason");
        Assert.Equal(1, scheduler.PendingCount, "the newly scheduled new-round work is still pending");
        Assert.Equal(12L, scheduler.NextDueTick, "new work is due two ticks after the round-ending tick");
        Assert.NotNull(afterEnd, "the callback scheduled new work");
        Assert.Equal(scheduler.Epochs.Current, afterEnd!.Epoch, "work scheduled after EndRound captures the new epoch");

        clock.Advance(2);
        var second = scheduler.RunDue();

        Assert.SequenceEqual(new[] { "round-ender", "new-round" }, calls, "new-epoch work runs normally");
        Assert.Equal(1, second.Executed, "the new-round callback executed");
        Assert.Equal(0, second.StaleEpoch, "the new epoch is valid");
        Assert.Equal(0, scheduler.PendingCount, "nothing remains pending");
        Assert.Equal(0, generation.Leases.Count, "all handles released their leases");
    }

    [Test("Scheduler_UnloadDuringCallback_RevokesRemainingDueWork_ReportedAsStaleGeneration")]
    public void Scheduler_UnloadDuringCallback_RevokesRemainingDueWork_ReportedAsStaleGeneration()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = new List<string>();

        scheduler.Schedule(generation, 10, () => { calls.Add("unloader"); generation.Unload(); }, label: "unloader");
        var remaining = scheduler.Schedule(generation, 10, () => calls.Add("remaining"), label: "remaining");

        clock.Advance(10);
        var result = scheduler.RunDue();

        Assert.SequenceEqual(new[] { "unloader" }, calls, "the remaining due callback never runs after the generation unloads");
        Assert.Equal(1, result.Executed, "only the unloader executed");
        Assert.Equal(1, result.StaleGeneration, "the remaining entry is reported as stale generation, matching its close reason");
        Assert.Equal(0, result.StaleEpoch, "no epoch staleness is involved");
        Assert.Equal(0, result.Cancelled, "unload is not counted as an explicit cancel");
        Assert.Empty(result.Faults, "no faults");
        Assert.Equal(DeferredCloseReason.GenerationUnloaded, remaining.CloseReason!.Value, "typed GenerationUnloaded reason");
        Assert.Equal(0, scheduler.PendingCount, "nothing remains pending");
        Assert.Equal(0, generation.Leases.Count, "the unloaded handle's lease was revoked exactly once");
        Assert.Throws<GenerationNotActiveException>(
            () => scheduler.Schedule(generation, 1, () => { }),
            "a dead generation cannot schedule new deferred work");
    }

    [Test("Scheduler_CancelByToken_SubsetMatches_AndCombiningTokensRequiresAgreement")]
    public void Scheduler_CancelByToken_SubsetMatches_AndCombiningTokensRequiresAgreement()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = new List<string>();
        var both = DeferredToken.Combine(DeferredToken.ForPlayer(7), DeferredToken.ForEntity(9));

        scheduler.Schedule(generation, 5, () => calls.Add("player+entity"), token: both);
        scheduler.Schedule(generation, 5, () => calls.Add("player-only"), token: DeferredToken.ForPlayer(7));
        scheduler.Schedule(generation, 5, () => calls.Add("entity-only"), token: DeferredToken.ForEntity(9));
        scheduler.Schedule(generation, 5, () => calls.Add("untokened"));

        Assert.Equal(0, scheduler.CancelByToken(DeferredToken.None), "an empty filter matches nothing");
        Assert.Equal(2, scheduler.CancelByToken(DeferredToken.ForEntity(9)),
            "an entity filter matches both entity-only and player+entity work");
        Assert.Equal(0, scheduler.CancelByToken(DeferredToken.ForEntity(9)), "cancelling again matches nothing");
        Assert.Equal(1, scheduler.CancelByToken(DeferredToken.ForPlayer(7)),
            "a player filter matches only the still-pending player-only work");
        Assert.Equal(1, scheduler.PendingCount, "only the untokened work remains pending");

        clock.Advance(5);
        var result = scheduler.RunDue();

        Assert.SequenceEqual(new[] { "untokened" }, calls, "no cancelled token-owned work executes");
        Assert.Equal(1, result.Executed, "the untokened callback ran");
        Assert.Equal(3, result.Cancelled, "the three cancelled handles are reported as Cancelled");
        Assert.Equal(0, generation.Leases.Count, "every handle, cancelled or completed, released its lease");
        Assert.Throws<ArgumentException>(
            () => DeferredToken.Combine(DeferredToken.ForPlayer(1), DeferredToken.ForPlayer(2)),
            "combining tokens that disagree on a part is an error");
    }

    [Test("Scheduler_Repeating_SelfCancelDuringCallback_StopsFutureOccurrences")]
    public void Scheduler_Repeating_SelfCancelDuringCallback_StopsFutureOccurrences()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = 0;
        DeferredHandle? handle = null;
        handle = scheduler.ScheduleRepeating(generation, intervalTicks: 5, () => { calls++; handle!.Cancel(); }, label: "self-cancel");

        var first = scheduler.RunDue();
        Assert.Equal(1, first.Executed, "the first occurrence runs");
        Assert.True(handle!.IsCancelled, "cancelling from inside the callback closes the repeating handle");
        Assert.Equal(0, scheduler.PendingCount, "no future occurrence is pending");
        Assert.Equal(0, generation.Leases.Count, "the lease is released on self-cancel");

        clock.Advance(5);
        var second = scheduler.RunDue();
        Assert.Equal(0, second.Executed, "a self-cancelled repeating callback does not run again");
        Assert.Equal(1, calls, "only one invocation happened");
    }

    [Test("Scheduler_Dispose_IsIdempotent_ClosesPendingWork_AndRejectsNewWork")]
    public void Scheduler_Dispose_IsIdempotent_ClosesPendingWork_AndRejectsNewWork()
    {
        var (clock, _, scheduler, generation) = Create();
        var calls = 0;
        var handle = scheduler.Schedule(generation, 5, () => calls++, label: "pending");

        scheduler.Dispose();
        scheduler.Dispose();

        Assert.True(handle.IsCancelled, "dispose closes pending handles");
        Assert.Equal(DeferredCloseReason.SchedulerDisposed, handle.CloseReason!.Value, "typed SchedulerDisposed reason");
        Assert.Equal(0, scheduler.PendingCount, "no pending work remains");
        Assert.Equal(0, generation.Leases.Count, "disposing the scheduler releases generation leases");

        clock.Advance(5);
        var result = scheduler.RunDue();
        Assert.Equal(0, result.Executed, "a disposed scheduler executes nothing");
        Assert.Equal(0, calls, "the callback never ran");
        Assert.Throws<ObjectDisposedException>(
            () => scheduler.Schedule(generation, 1, () => { }),
            "the disposed scheduler rejects new work");
    }
}
