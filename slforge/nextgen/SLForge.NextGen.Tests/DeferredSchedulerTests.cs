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
}
