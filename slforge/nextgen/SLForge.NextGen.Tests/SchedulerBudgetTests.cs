using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Deterministic tests for the per-tick deferred-work budget (ADR D-018). A
/// zero-delay self-rescheduling chain cannot starve the host tick: each tick
/// dequeues at most <see cref="DeferredScheduler.MaxEntriesPerTick"/> entries,
/// the remaining due work is untouched and carried to the next tick in its
/// original (due tick, sequence) order, and nothing is lost or duplicated.
/// Budget units include rejected (cancelled/stale/invalid-token) entries and
/// re-armed repeating entries, not only callbacks. Everything is driven by an
/// injected <see cref="GameClock"/>; there are no sleeps, timers or wall-clock
/// reads.
/// </summary>
public sealed class SchedulerBudgetTests
{
    private static (GameClock Clock, DeferredScheduler Scheduler, PluginGeneration Generation) Create(
        int budget = DeferredScheduler.DefaultMaxEntriesPerTick,
        long initialTick = 0)
    {
        var clock = new GameClock(initialTick);
        var scheduler = new DeferredScheduler(clock, new RoundEpochSource(1, 0), budget);
        var generation = new PluginGeneration(GenerationId.FromValue("budget", 1), clock);
        generation.Enable();
        return (clock, scheduler, generation);
    }

    [Test("AC-POST-04 Scheduler_ZeroDelaySelfReschedulingChain_IsBoundedPerTick_AndResumesWithoutLoss")]
    public void Scheduler_ZeroDelaySelfReschedulingChain_IsBoundedPerTick_AndResumesWithoutLoss()
    {
        var (clock, scheduler, generation) = Create(budget: 4);
        var calls = 0;
        const int total = 10;

        // Stage 2 ran this chain to completion inside one RunDue: every link is
        // due immediately, so the pass keeps finding new work at the same tick.
        void Chain()
        {
            calls++;
            if (calls < total)
            {
                scheduler.Schedule(generation, 0, Chain, label: "chain");
            }
        }

        scheduler.Schedule(generation, 0, Chain, label: "chain");

        var first = scheduler.RunDue();
        Assert.Equal(4, calls, "one tick executes at most the budget even though every link reschedules at delay 0");
        Assert.Equal(4, first.Executed, "all four budget units went to executed callbacks");
        Assert.True(first.BudgetExhausted, "the chain still had due work when the budget ran out");
        Assert.Equal(1, first.CarriedOver, "the next link is still queued and due");
        Assert.Equal(1, scheduler.PendingCount, "the carried link stays pending, not lost");
        Assert.Equal(0L, scheduler.NextDueTick, "the carried link keeps its due tick of 0");
        Assert.Equal(0, first.Cancelled + first.StaleGeneration + first.StaleEpoch + first.InvalidToken,
            "no work was rejected; the budget stopped a healthy chain");

        clock.Advance(1);
        var second = scheduler.RunDue();
        Assert.Equal(8, calls, "the chain resumes at the next tick and spends the next budget");
        Assert.Equal(4, second.Executed, "the second tick executes four more links");
        Assert.True(second.BudgetExhausted, "the chain is still longer than the budget");
        Assert.Equal(1, second.CarriedOver, "one link carries into the following tick");

        clock.Advance(1);
        var third = scheduler.RunDue();
        Assert.Equal(total, calls, "every link eventually ran, each exactly once");
        Assert.Equal(2, third.Executed, "the final two links fit in the last tick's budget");
        Assert.False(third.BudgetExhausted, "the chain finished within the budget");
        Assert.Equal(0, third.CarriedOver, "nothing was carried over");
        Assert.Equal(0, scheduler.PendingCount, "no handle is left pending");
        Assert.Equal(-1L, scheduler.NextDueTick, "nothing remains queued");
        Assert.Equal(0, generation.Leases.Count, "no generation lease is left behind");
    }

    [Test("Scheduler_NewZeroDelayWork_DoesNotOvertakeAlreadyQueuedSameTickWork")]
    public void Scheduler_NewZeroDelayWork_DoesNotOvertakeAlreadyQueuedSameTickWork()
    {
        var (clock, scheduler, generation) = Create(budget: 3);
        var order = new List<string>();

        scheduler.Schedule(generation, 0, () =>
        {
            order.Add("A");
            // A schedules new zero-delay work from inside its callback. It gets a
            // later sequence than B and C, which were already queued this tick.
            scheduler.Schedule(generation, 0, () => order.Add("D-new"), label: "D");
        }, label: "A");
        scheduler.Schedule(generation, 0, () => order.Add("B"), label: "B");
        scheduler.Schedule(generation, 0, () => order.Add("C"), label: "C");

        var first = scheduler.RunDue();
        Assert.SequenceEqual(new[] { "A", "B", "C" }, order,
            "already-queued same-tick work keeps priority over the newly scheduled zero-delay entry");
        Assert.True(first.BudgetExhausted, "the new zero-delay entry is still due when the budget is spent");
        Assert.Equal(1, first.CarriedOver, "the newly scheduled entry is carried over, not dropped");
        Assert.Equal(1, scheduler.PendingCount, "the carried entry remains pending");

        clock.Advance(1);
        var second = scheduler.RunDue();
        Assert.SequenceEqual(new[] { "A", "B", "C", "D-new" }, order,
            "the carried zero-delay work runs on the next tick");
        Assert.Equal(1, second.Executed, "only the carried entry ran");
        Assert.False(second.BudgetExhausted, "the pass finished within the budget");
        Assert.Equal(0, scheduler.PendingCount, "everything completed");
    }

    [Test("Scheduler_BudgetCarryOver_RunsBeforeLaterDueWork_InDueThenSequenceOrder")]
    public void Scheduler_BudgetCarryOver_RunsBeforeLaterDueWork_InDueThenSequenceOrder()
    {
        var (clock, scheduler, generation) = Create(budget: 2);
        var order = new List<string>();

        scheduler.Schedule(generation, 0, () => order.Add("X"), label: "X");
        scheduler.Schedule(generation, 0, () => order.Add("Y"), label: "Y");
        scheduler.Schedule(generation, 0, () => order.Add("Z"), label: "Z");

        var first = scheduler.RunDue();
        Assert.SequenceEqual(new[] { "X", "Y" }, order, "the first two due entries run in sequence order");
        Assert.Equal(1, first.CarriedOver, "Z is still due at the end of the pass");
        Assert.Equal(0L, scheduler.NextDueTick, "the carried Z is still due at tick 0");

        clock.Advance(1);
        scheduler.Schedule(generation, 0, () => order.Add("W"), label: "W"); // due tick 1, later sequence
        var second = scheduler.RunDue();
        Assert.SequenceEqual(new[] { "X", "Y", "Z", "W" }, order,
            "carried work due at tick 0 runs before work due at tick 1");
        Assert.Equal(2, second.Executed, "both the carried entry and the new one ran");
        Assert.False(second.BudgetExhausted, "the pass completed within the budget");
        Assert.Equal(0, second.CarriedOver, "nothing was carried over");
        Assert.Equal(0, scheduler.PendingCount, "everything completed");
    }

    [Test("Scheduler_BudgetCountsCancelledTombstones_AndCarriesLiveWork")]
    public void Scheduler_BudgetCountsCancelledTombstones_AndCarriesLiveWork()
    {
        var (clock, scheduler, generation) = Create(budget: 2);
        var calls = 0;

        var a = scheduler.Schedule(generation, 0, () => calls++, label: "A");
        var b = scheduler.Schedule(generation, 0, () => calls++, label: "B");
        scheduler.Schedule(generation, 0, () => calls++, label: "C");
        scheduler.Schedule(generation, 0, () => calls++, label: "D");
        Assert.True(a.Cancel(), "A was cancelled after being queued");
        Assert.True(b.Cancel(), "B was cancelled after being queued");

        var first = scheduler.RunDue();
        Assert.Equal(0, first.Executed, "no live callback fits before the tombstones consume the budget");
        Assert.Equal(2, first.Cancelled, "the two cancelled tombstones were dequeued and reported");
        Assert.True(first.BudgetExhausted, "the budget was spent on rejected entries, and live work was still due");
        Assert.Equal(2, first.CarriedOver, "the two live entries are carried, untouched");
        Assert.Equal(2, scheduler.PendingCount, "both live entries remain pending");
        Assert.Equal(0L, scheduler.NextDueTick, "the carried live entries are still due at tick 0");
        Assert.Equal(0, calls, "no live callback ran at tick 0");

        clock.Advance(1);
        var second = scheduler.RunDue();
        Assert.Equal(2, second.Executed, "the carried live callbacks run at the next tick");
        Assert.Equal(2, calls, "each live callback ran exactly once");
        Assert.Equal(0, scheduler.PendingCount, "everything completed");
        Assert.Equal(0, generation.Leases.Count, "no generation lease is left behind");
    }

    [Test("Scheduler_RepeatingEntry_CountsAgainstBudget_AndReArmsBeforeCallback")]
    public void Scheduler_RepeatingEntry_CountsAgainstBudget_AndReArmsBeforeCallback()
    {
        var (clock, scheduler, generation) = Create(budget: 1);
        var repeatCalls = 0;
        var otherCalls = 0;

        var repeat = scheduler.ScheduleRepeating(generation, 5, () => repeatCalls++, label: "repeat");
        scheduler.Schedule(generation, 0, () => otherCalls++, label: "other");

        var first = scheduler.RunDue();
        Assert.Equal(1, repeatCalls, "the repeating entry ran once");
        Assert.Equal(0, otherCalls, "the single budget unit went to the repeating entry");
        Assert.True(first.BudgetExhausted, "other due work was still queued when the budget ran out");
        Assert.Equal(1, first.CarriedOver, "the other due work is carried");
        Assert.True(repeat.IsPending, "the repeating entry stays pending after re-arming");
        Assert.Equal(0L, scheduler.NextDueTick, "the carried other work is still due at tick 0");

        clock.Advance(1);
        var second = scheduler.RunDue();
        Assert.Equal(1, repeatCalls, "the repeating entry is not due at tick 1");
        Assert.Equal(1, otherCalls, "the carried work ran at tick 1");
        Assert.Equal(5L, scheduler.NextDueTick, "the repeat was re-armed for tick 0 + interval 5");
        Assert.False(second.BudgetExhausted, "the pass finished within the budget");

        clock.Advance(4);
        var third = scheduler.RunDue();
        Assert.Equal(2, repeatCalls, "the repeat runs again at its re-armed tick");
        Assert.Equal(1, otherCalls, "the one-shot work does not run again");
        Assert.Equal(10L, scheduler.NextDueTick, "the repeat re-armed again at tick 5 + interval 5");
        Assert.True(repeat.IsPending, "the repeating handle remains pending");
        Assert.False(third.BudgetExhausted, "a single due repeat fits the budget");

        Assert.True(repeat.Cancel(), "the repeating handle can still be cancelled");
        Assert.Equal(0, scheduler.PendingCount, "no handle is left pending after cancel");
        Assert.Equal(0, generation.Leases.Count, "no generation lease is left behind");
    }

    [Test("Scheduler_DefaultBudget_Is1024_AndIntMaxValue_RestoresUnboundedLegacyPass")]
    public void Scheduler_DefaultBudget_Is1024_AndIntMaxValue_RestoresUnboundedLegacyPass()
    {
        Assert.Equal(1024, DeferredScheduler.DefaultMaxEntriesPerTick, "the D-018 default is 1024 entries per tick");
        var (clock, scheduler, generation) = Create();
        Assert.Equal(1024, scheduler.MaxEntriesPerTick, "a scheduler created without a budget uses the default");
        const int total = 1100;
        var calls = 0;

        void Chain()
        {
            calls++;
            if (calls < total)
            {
                scheduler.Schedule(generation, 0, Chain, label: "chain");
            }
        }

        scheduler.Schedule(generation, 0, Chain, label: "chain");
        var first = scheduler.RunDue();
        Assert.Equal(1024, calls, "the default budget stops the chain after exactly 1024 dequeued entries");
        Assert.Equal(1024, first.Executed, "all budget units were executed callbacks");
        Assert.True(first.BudgetExhausted, "76 links remained due when the default budget ran out");
        Assert.Equal(1, first.CarriedOver, "only the next chain link is queued; the rest were never scheduled yet");
        Assert.Equal(1, scheduler.PendingCount, "the carried link remains pending");

        clock.Advance(1);
        var second = scheduler.RunDue();
        Assert.Equal(total, calls, "the remaining 76 links run at the next tick");
        Assert.Equal(76, second.Executed, "the remaining chain fits in the next tick's budget");
        Assert.False(second.BudgetExhausted, "the chain completed within budget");
        Assert.Equal(0, scheduler.PendingCount, "everything completed");

        var (_, legacy, legacyGeneration) = Create(budget: int.MaxValue);
        var legacyCalls = 0;

        void LegacyChain()
        {
            legacyCalls++;
            if (legacyCalls < total)
            {
                legacy.Schedule(legacyGeneration, 0, LegacyChain, label: "legacy");
            }
        }

        legacy.Schedule(legacyGeneration, 0, LegacyChain, label: "legacy");
        var legacyResult = legacy.RunDue();
        Assert.Equal(total, legacyCalls, "int.MaxValue disables the per-tick cap explicitly and restores Stage 2 semantics");
        Assert.Equal(total, legacyResult.Executed, "the whole chain ran inside one pass");
        Assert.False(legacyResult.BudgetExhausted, "no budget stopped the legacy pass");
        Assert.Equal(0, legacyResult.CarriedOver, "nothing was carried over");
        Assert.Equal(0, legacy.PendingCount, "everything completed");
    }

    [Test("Scheduler_PerTickBudget_IsSharedByRunDueCallsAtTheSameTick_AndResetsWhenTheClockAdvances")]
    public void Scheduler_PerTickBudget_IsSharedByRunDueCallsAtTheSameTick_AndResetsWhenTheClockAdvances()
    {
        var (clock, scheduler, generation) = Create(budget: 2, initialTick: 5);
        var calls = 0;
        scheduler.Schedule(generation, 0, () => calls++, label: "one");
        scheduler.Schedule(generation, 0, () => calls++, label: "two");
        scheduler.Schedule(generation, 0, () => calls++, label: "three");

        var first = scheduler.RunDue();
        Assert.Equal(2, calls, "the first call spends the whole tick budget");
        Assert.True(first.BudgetExhausted, "one due entry remained");
        Assert.Equal(1, first.CarriedOver, "one entry was carried over");

        // No clock advance: the shared tick budget is already spent, so another
        // RunDue call at the same tick must not process the carried entry.
        var second = scheduler.RunDue();
        Assert.Equal(2, calls, "a second RunDue call in the same clock tick cannot bypass the spent budget");
        Assert.Equal(0, second.Executed, "the second call executed nothing");
        Assert.True(second.BudgetExhausted, "the budget is still exhausted for this tick");
        Assert.Equal(1, second.CarriedOver, "the one due entry is still carried");
        Assert.Equal(1, scheduler.PendingCount, "the carried entry stays pending");
        Assert.Equal(5L, scheduler.NextDueTick, "the carried work's due tick is still tick 5");

        clock.Advance(1);
        var third = scheduler.RunDue();
        Assert.Equal(3, calls, "advancing the shared clock opens a new budget");
        Assert.Equal(1, third.Executed, "the carried entry ran at tick 6");
        Assert.False(third.BudgetExhausted, "the pass finished within the new budget");
        Assert.Equal(0, third.CarriedOver, "nothing was carried over");
        Assert.Equal(0, scheduler.PendingCount, "everything completed");
    }

    [Test("Scheduler_BudgetOption_RejectsNonPositiveValues_AndRaisingItMidTickAllowsMoreWork")]
    public void Scheduler_BudgetOption_RejectsNonPositiveValues_AndRaisingItMidTickAllowsMoreWork()
    {
        Assert.Throws<ArgumentOutOfRangeException>(
            () => new DeferredScheduler(maxEntriesPerTick: 0),
            "a zero per-tick budget is rejected");
        Assert.Throws<ArgumentOutOfRangeException>(
            () => new DeferredScheduler(maxEntriesPerTick: -1),
            "a negative per-tick budget is rejected");

        var (_, scheduler, generation) = Create(budget: 1);
        var calls = 0;
        scheduler.Schedule(generation, 0, () => calls++, label: "one");
        scheduler.Schedule(generation, 0, () => calls++, label: "two");

        var first = scheduler.RunDue();
        Assert.Equal(1, calls, "the initial budget allows one entry");
        Assert.True(first.BudgetExhausted, "the second entry was left for later");
        Assert.Equal(1, first.CarriedOver, "the second entry is still queued");

        scheduler.MaxEntriesPerTick = 2;
        var second = scheduler.RunDue();
        Assert.Equal(2, calls, "raising the budget mid-tick lets the remaining work run");
        Assert.Equal(1, second.Executed, "only the carried entry remained");
        Assert.False(second.BudgetExhausted, "the increased budget covers the remaining entry");
        Assert.Equal(0, scheduler.PendingCount, "everything completed");

        Assert.Throws<ArgumentOutOfRangeException>(() => scheduler.MaxEntriesPerTick = 0,
            "a zero budget is rejected by the setter");
        Assert.Throws<ArgumentOutOfRangeException>(() => scheduler.MaxEntriesPerTick = -5,
            "a negative budget is rejected by the setter");
        Assert.Equal(2, scheduler.MaxEntriesPerTick, "a rejected update leaves the previous budget in place");
    }
}
