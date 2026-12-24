using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Audit of global (unscoped) deferred tasks at generation unload. Unscoped global
/// work (scheduled with <see cref="DeferredScheduler.ScheduleGlobal"/>) has no
/// owning generation and no generation lease, so unloading a generation or
/// cancelling another generation's ownership must not cancel it. Conversely,
/// <see cref="DeferredScope.Global"/> work scheduled through
/// <see cref="DeferredScheduler.Schedule"/> is still generation-owned: global
/// scope exempts work from round changes, not from its owner's unload. Global work
/// remains reachable by token filters, CancelAll and scheduler disposal.
/// Scheduler-specific tests for callbacks live in DeferredSchedulerTests; budget
/// tests live in SchedulerBudgetTests.
/// </summary>
public sealed class LifecycleGlobalTaskTests
{
    private static (GameClock Clock, RoundEpochSource Epochs, DeferredScheduler Scheduler, PluginGeneration A, PluginGeneration B) Create()
    {
        var clock = new GameClock(0);
        var epochs = new RoundEpochSource(1, 0);
        var scheduler = new DeferredScheduler(clock, epochs);
        var a = new PluginGeneration(GenerationId.FromValue("alpha", 1), clock);
        var b = new PluginGeneration(GenerationId.FromValue("beta", 1), clock);
        a.Enable();
        b.Enable();
        return (clock, epochs, scheduler, a, b);
    }

    [Test("AC-POST-05 Unload_Generation_KeepsUnscopedGlobalWork_AndOtherGenerationsWork_Running")]
    public void Unload_Generation_KeepsUnscopedGlobalWork_AndOtherGenerationsWork_Running()
    {
        var (clock, _, scheduler, a, b) = Create();
        var order = new List<string>();
        var global = scheduler.ScheduleGlobal(5, () => order.Add("global"), label: "global");
        var bWork = scheduler.Schedule(b, 5, () => order.Add("b"), label: "b");
        var aWork = scheduler.Schedule(a, 5, () => order.Add("a"), label: "a");

        a.Unload();

        Assert.True(aWork.IsCancelled, "A's own work is revoked by its unload");
        Assert.Equal(DeferredCloseReason.GenerationUnloaded, aWork.CloseReason!.Value, "typed GenerationUnloaded reason");
        Assert.True(global.IsPending, "unscoped global work is not cancelled by a generation unload");
        Assert.True(bWork.IsPending, "another generation's work is not cancelled by A's unload");
        Assert.Equal(2, scheduler.PendingCount, "only the unloaded generation's work left the pending set");
        Assert.Equal(0, a.Leases.Count, "A's lease ledger is empty after unload");
        Assert.Equal(1, b.Leases.Count, "B's lease is untouched by A's unload");

        clock.Advance(5);
        var result = scheduler.RunDue();
        Assert.SequenceEqual(new[] { "global", "b" }, order, "global and B work still run; A's callback never runs");
        Assert.Equal(2, result.Executed, "both surviving callbacks executed");
        Assert.Equal(1, result.StaleGeneration, "A's already-closed queued entry is reported as stale when dequeued");
        Assert.True(global.IsCompleted, "global work completed normally");
        Assert.True(bWork.IsCompleted, "B's work completed normally");
        Assert.Equal(0, scheduler.PendingCount, "no work remains pending");
        Assert.Equal(0, b.Leases.Count, "B's lease was released when its work completed");
    }

    [Test("Unload_GlobalScopeWorkOwnedByGeneration_IsRevoked_WhileUnscopedGlobalSurvives")]
    public void Unload_GlobalScopeWorkOwnedByGeneration_IsRevoked_WhileUnscopedGlobalSurvives()
    {
        var (clock, _, scheduler, a, _) = Create();
        var calls = new List<string>();

        var globalScoped = scheduler.Schedule(a, 5, () => calls.Add("global-scoped"),
            scope: DeferredScope.Global, label: "global-scoped");
        var unscoped = scheduler.ScheduleGlobal(5, () => calls.Add("unscoped"), label: "unscoped");
        var roundScoped = scheduler.Schedule(a, 5, () => calls.Add("round-scoped"), label: "round-scoped");

        Assert.Equal(2, a.Leases.Count, "both generation-owned entries hold a lease");
        a.Unload();

        Assert.True(globalScoped.IsCancelled, "global scope outlives round changes but not its owner's unload");
        Assert.Equal(DeferredCloseReason.GenerationUnloaded, globalScoped.CloseReason!.Value, "typed GenerationUnloaded reason");
        Assert.True(roundScoped.IsCancelled, "round-scoped work is revoked too");
        Assert.True(unscoped.IsPending, "unscoped global work has no owner and is not revoked");
        Assert.Equal(1, scheduler.PendingCount, "only the unscoped entry remains pending");
        Assert.Equal(0, a.Leases.Count, "all leases of the unloaded generation were released");

        clock.Advance(5);
        scheduler.EndRound();
        var result = scheduler.RunDue();
        Assert.SequenceEqual(new[] { "unscoped" }, calls,
            "only the unscoped global callback runs, after both an unload and a round change");
        Assert.Equal(1, result.Executed, "one callback executed");
        Assert.Equal(2, result.StaleGeneration, "both revoked generation-owned entries are reported as stale");
        Assert.Equal(0, result.StaleEpoch, "the unscoped callback is not epoch-checked");
        Assert.Equal(0, scheduler.PendingCount, "everything completed");
    }

    [Test("Unload_UnscopedGlobalWork_IsNotInAnyLeaseLedger_AndCancelGenerationLeavesItAlone")]
    public void Unload_UnscopedGlobalWork_IsNotInAnyLeaseLedger_AndCancelGenerationLeavesItAlone()
    {
        var (clock, _, scheduler, a, b) = Create();
        var globalCalls = 0;
        var ownedCalls = 0;
        var global = scheduler.ScheduleGlobal(5, () => globalCalls++, label: "global");
        var aWork = scheduler.Schedule(a, 5, () => ownedCalls++, label: "a");
        var bWork = scheduler.Schedule(b, 5, () => ownedCalls++, label: "b");

        Assert.Equal(1, a.Leases.Count, "only the generation-owned entry holds an A lease");
        Assert.Equal(1, b.Leases.Count, "only the generation-owned entry holds a B lease");

        Assert.Equal(1, scheduler.CancelGeneration(a.Id), "targeted cancellation closes exactly the owned entry");
        Assert.True(aWork.IsCancelled, "A's owned entry is cancelled");
        Assert.Equal(DeferredCloseReason.Cancelled, aWork.CloseReason!.Value,
            "CancelGeneration closes as Cancelled, not GenerationUnloaded");
        Assert.True(global.IsPending, "the unscoped global entry is not matched by owner cancellation");
        Assert.True(bWork.IsPending, "B's entry is not matched by A's cancellation");
        Assert.Equal(0, a.Leases.Count, "the cancelled A entry released its lease");
        Assert.Equal(1, b.Leases.Count, "B's lease is untouched");
        Assert.Equal(2, scheduler.PendingCount, "global and B remain pending");

        a.Unload(); // The generation is unloaded after its work was already cancelled.
        Assert.True(global.IsPending, "A's unload after a targeted cancel still does not touch unscoped global work");
        Assert.True(bWork.IsPending, "A's unload still does not touch B's work");

        clock.Advance(5);
        var result = scheduler.RunDue();
        Assert.Equal(1, globalCalls, "the global callback ran");
        Assert.Equal(1, ownedCalls, "only B's callback ran");
        Assert.Equal(2, result.Executed, "global and B callbacks executed");
        Assert.Equal(1, result.Cancelled, "A's cancelled tombstone was dequeued and reported");
        Assert.Equal(0, result.StaleGeneration, "A's entry was closed by cancellation, not by unload");
        Assert.Equal(0, scheduler.PendingCount, "no work remains pending");
        Assert.Equal(0, b.Leases.Count, "B's lease was released when its work completed");
    }

    [Test("Unload_GlobalWork_HasNoOwnerLease_ButTokenAndDisposeStillReachIt")]
    public void Unload_GlobalWork_HasNoOwnerLease_ButTokenAndDisposeStillReachIt()
    {
        var (clock, _, scheduler, a, _) = Create();
        var suppressedCalls = 0;
        var survivingCalls = 0;
        var token = DeferredToken.ForPlayer(42);

        var byToken = scheduler.ScheduleGlobal(3, () => suppressedCalls++, token: token, label: "by-token");
        var allA = scheduler.ScheduleGlobal(3, () => survivingCalls++, label: "all-a");
        var allB = scheduler.ScheduleGlobal(3, () => survivingCalls++, label: "all-b");
        scheduler.Schedule(a, 3, () => survivingCalls++, label: "owned");

        a.Unload();
        Assert.True(byToken.IsPending, "global token-tagged work survives an unrelated generation unload");
        Assert.Equal(1, scheduler.CancelByToken(token), "the token filter reaches global work without an owner");
        Assert.True(byToken.IsCancelled, "token-filtered global work is cancelled");
        Assert.Equal(DeferredCloseReason.Cancelled, byToken.CloseReason!.Value, "typed Cancelled reason");
        Assert.True(allA.IsPending, "other global work is untouched by the token filter");
        Assert.True(allB.IsPending, "other global work is untouched by the token filter");

        clock.Advance(3);
        var first = scheduler.RunDue();
        Assert.Equal(0, suppressedCalls, "token-cancelled global work never runs");
        Assert.Equal(2, survivingCalls, "the remaining global callbacks ran even though a generation unloaded");
        Assert.Equal(1, first.Cancelled, "the token-cancelled tombstone was reported as Cancelled");
        Assert.Equal(1, first.StaleGeneration, "the unloaded generation's tombstone was reported as StaleGeneration");

        var lateGlobal = scheduler.ScheduleGlobal(1, () => survivingCalls++, label: "late");
        scheduler.Dispose();
        Assert.True(lateGlobal.IsCancelled, "disposing the scheduler cancels outstanding global work");
        Assert.Equal(DeferredCloseReason.SchedulerDisposed, lateGlobal.CloseReason!.Value, "typed SchedulerDisposed reason");

        clock.Advance(1);
        var afterDispose = scheduler.RunDue();
        Assert.Equal(0, afterDispose.Executed, "a disposed scheduler runs nothing");
        Assert.Equal(2, survivingCalls, "no callback ran after dispose");
        Assert.Equal(0, scheduler.PendingCount, "no work remains pending after dispose");
    }
}
