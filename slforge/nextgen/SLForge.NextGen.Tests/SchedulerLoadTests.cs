using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;
using SLForge.Testing;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Breadth load scenarios for the deferred scheduler, driven through the
/// test-support <see cref="SchedulerHarness"/>. The per-tick budget's exact
/// carry-over and same-tick rules are covered by <c>SchedulerBudgetTests.cs</c>;
/// these tests add many generations and handles, mixed due ticks, repeated
/// intervals and zero-delay requeue chains, and assert the harness-level
/// contract: bounded work per tick, no loss, and no duplicated executions.
/// Everything is deterministic (virtual clock, no threads or sleeps).
/// </summary>
public sealed class SchedulerLoadTests
{
    [Test("SchedulerLoad_MixedDueTicksAndGenerations_DrainInDueThenSequenceOrder_WithinBudget")]
    public void MixedDueTicksAndGenerationsDrainInOrderWithinBudget()
    {
        const int budget = 12;
        const int generationCount = 6;
        const int handlesPerGeneration = 30;
        const long tickCount = 500;
        var harness = new SchedulerHarness(maxEntriesPerTick: budget);
        var generations = CreateGenerations(harness, "due", generationCount);

        var scheduled = new List<(string Label, int DueTick, int Sequence, bool Cancelled)>();
        var executed = new List<string>();

        for (int g = 0; g < generationCount; g++)
        {
            for (int h = 0; h < handlesPerGeneration; h++)
            {
                int dueTick = (h * 7 + g * 3) % 11;
                int sequence = scheduled.Count;
                string label = $"g{g}-h{h}";
                var handle = harness.Scheduler.ScheduleAt(
                    generations[g],
                    dueTick,
                    () => executed.Add(label),
                    label: label);

                // Cancel every eleventh handle before any tick runs. Cancelled
                // entries are tombstones and must never invoke their callback.
                bool cancelled = sequence % 11 == 0;
                if (cancelled)
                {
                    Assert.True(handle.Cancel(), $"handle {label} can be cancelled after scheduling");
                }

                scheduled.Add((label, dueTick, sequence, cancelled));
            }
        }

        string[] expectedOrder = scheduled
            .Where(entry => !entry.Cancelled)
            .OrderBy(entry => entry.DueTick)
            .ThenBy(entry => entry.Sequence)
            .Select(entry => entry.Label)
            .ToArray();

        DeferredRunResult first = harness.Pulse();
        Assert.True(first.Executed + first.Cancelled + first.StaleGeneration + first.StaleEpoch + first.InvalidToken <= budget,
            "the first tick never dequeues more than the per-tick budget");
        AssertWithinBudget(first, budget, "tick 0");

        long tick = 0;
        while (harness.HasPending && tick < tickCount)
        {
            tick++;
            DeferredRunResult result = harness.AdvanceFrame(1);
            AssertWithinBudget(result, budget, $"tick {tick}");
        }

        Assert.False(harness.HasPending, $"all scheduled handles drained within {tickCount} ticks after tick {tick}");
        Assert.SequenceEqual(
            expectedOrder,
            executed,
            "callbacks run once each in (due tick, scheduling sequence) order even when the budget carries work across ticks");
        Assert.Equal(expectedOrder.Length, executed.Count, "no callback ran twice");

        foreach (var entry in scheduled.Where(entry => entry.Cancelled))
        {
            Assert.False(executed.Contains(entry.Label), $"cancelled handle {entry.Label} never runs");
        }

        foreach (var generation in generations)
        {
            Assert.Equal(0, generation.Leases.Count, $"generation {generation.Id} has no deferred lease left after draining");
        }
    }

    [Test("SchedulerLoad_RepeatingIntervalsAcrossGenerations_RunOnEveryIntervalWithinBudget")]
    public void RepeatingIntervalsAcrossGenerationsRunOnEveryIntervalWithinBudget()
    {
        const int budget = 24;
        const int generationCount = 4;
        const int maxKnownInterval = 6;
        const long lastTick = 24;
        var harness = new SchedulerHarness(maxEntriesPerTick: budget);
        var generations = CreateGenerations(harness, "repeat", generationCount);
        var handles = new List<DeferredHandle>();
        var calls = new int[generationCount * maxKnownInterval];

        for (int g = 0; g < generationCount; g++)
        {
            for (int interval = 1; interval <= maxKnownInterval; interval++)
            {
                int generationIndex = g;
                int period = interval;
                int slot = generationIndex * maxKnownInterval + (period - 1);
                var handle = harness.Scheduler.ScheduleRepeating(
                    generations[g],
                    period,
                    () => calls[slot]++,
                    initialDelayTicks: 0,
                    label: $"g{g}-every-{period}");
                handles.Add(handle);
            }
        }

        DeferredRunResult first = harness.Pulse();
        Assert.Equal(generationCount * maxKnownInterval, first.Executed,
            "all repeating handles are due at tick 0 and fit the budget");
        Assert.False(first.BudgetExhausted, "the tick-0 pass is not budget-limited");
        Assert.False(first.CarriedOver != 0, "no work is carried over at tick 0");

        for (long tick = 0; tick <= lastTick; tick++)
        {
            if (tick > 0)
            {
                DeferredRunResult result = harness.AdvanceFrame(1);
                int expectedThisTick = 0;
                for (int interval = 1; interval <= maxKnownInterval; interval++)
                {
                    if (tick % interval == 0)
                    {
                        expectedThisTick += generationCount;
                    }
                }

                Assert.Equal(expectedThisTick, result.Executed,
                    $"tick {tick} runs each repeating handle whose interval divides the tick");
                Assert.False(result.BudgetExhausted, $"tick {tick} fits the budget");
                Assert.Equal(0, result.CarriedOver, $"tick {tick} carries nothing over");
            }

            for (int g = 0; g < generationCount; g++)
            {
                for (int interval = 1; interval <= maxKnownInterval; interval++)
                {
                    int expectedCalls = (int)(tick / interval) + 1;
                    int actual = calls[g * maxKnownInterval + (interval - 1)];
                    Assert.Equal(expectedCalls, actual,
                        $"g{g} every {interval} ticks has run {expectedCalls} time(s) by tick {tick}");
                }
            }
        }

        foreach (var generation in generations)
        {
            Assert.True(generation.Leases.Count > 0, $"generation {generation.Id} holds leases while its repeats are pending");
        }

        foreach (var handle in handles)
        {
            Assert.True(handle.Cancel(), $"repeating handle {handle.Label} can be cancelled");
        }

        Assert.Equal(0, harness.Scheduler.PendingCount, "no repeating handle remains pending after cancellation");
        foreach (var generation in generations)
        {
            Assert.Equal(0, generation.Leases.Count, $"generation {generation.Id} releases its leases after cancellation");
        }

        Assert.False(harness.HasPending, "nothing is left for the harness to run");
    }

    [Test("SchedulerLoad_ManyZeroDelayRequeues_AreBoundedPerTick_AndAllCompleteWithoutLoss")]
    public void ManyZeroDelayRequeuesAreBoundedPerTickAndAllCompleteWithoutLoss()
    {
        const int budget = 32;
        const int initialCount = 120;
        const int executionsPerChain = 2;
        var harness = new SchedulerHarness(maxEntriesPerTick: budget);
        PluginGeneration generation = CreateGenerations(harness, "requeue", 1)[0];
        var runs = new int[initialCount];
        var scheduled = 0;

        for (int i = 0; i < initialCount; i++)
        {
            int index = i;
            void Work()
            {
                runs[index]++;
                if (runs[index] == 1)
                {
                    harness.Scheduler.Schedule(generation, 0, () => runs[index]++, label: $"requeue-{index}");
                }
            }

            harness.Scheduler.Schedule(generation, 0, Work, label: $"first-{index}");
            scheduled++;
        }

        Assert.Equal(initialCount, scheduled, "every initial chain entry is scheduled");

        int totalExecutions = 0;
        int ticks = 1;
        DeferredRunResult first = harness.Pulse();
        AssertWithinBudget(first, budget, "tick 0");
        totalExecutions += first.Executed;

        // Every entry re-arms itself at delay 0 exactly once. The chain must be
        // bounded per tick and resume on the next tick until all 240 callbacks ran.
        int tick = 0;
        while (harness.HasPending && tick < 200)
        {
            tick++;
            DeferredRunResult result = harness.AdvanceFrame(1);
            AssertWithinBudget(result, budget, $"tick {tick}");
            totalExecutions += result.Executed;
            ticks++;
        }

        Assert.False(harness.HasPending, $"the zero-delay requeue load drained after {tick} advanced tick(s)");
        Assert.Equal(initialCount * executionsPerChain, totalExecutions,
            "every chain callback ran exactly twice across all ticks");
        Assert.True(ticks > 1, "the budget forced the 240 executions across more than one tick");
        Assert.True(ticks >= (initialCount * executionsPerChain + budget - 1) / budget,
            "at least ceil(total / budget) ticks are needed, so no tick exceeded the budget");

        for (int i = 0; i < initialCount; i++)
        {
            Assert.Equal(executionsPerChain, runs[i], $"chain {i} ran exactly twice");
        }

        Assert.Equal(0, harness.Scheduler.PendingCount, "no zero-delay work is left pending");
        Assert.Equal(0, generation.Leases.Count, "no deferred lease is left behind");
    }

    [Test("SchedulerLoad_BudgetExhausted_RunNextDueSharesTheTickBudget_AdvanceFrameResumes")]
    public void BudgetExhaustedRunNextDueSharesTheTickBudget()
    {
        const int budget = 4;
        const int scheduled = 10;
        var harness = new SchedulerHarness(maxEntriesPerTick: budget);
        PluginGeneration generation = CreateGenerations(harness, "shared-budget", 1)[0];
        int calls = 0;
        for (int i = 0; i < scheduled; i++)
        {
            harness.Scheduler.Schedule(generation, 0, () => calls++, label: $"due-{i}");
        }

        DeferredRunResult first = harness.Pulse();
        Assert.Equal(budget, first.Executed, "the first pass spends the whole tick budget");
        Assert.True(first.BudgetExhausted, "due work remains after the budget is spent");
        Assert.Equal(scheduled - budget, first.CarriedOver, "the rest is still queued and due");
        Assert.Equal(scheduled - budget, harness.Scheduler.PendingCount, "carried work is not lost");

        // RunNextDue cannot bypass the budget: the carried work is due at the current
        // tick, so the clock does not move and the same tick's budget is already spent.
        // It reports exhaustion again and makes no progress; a caller must advance the
        // clock (AdvanceFrame) to give the scheduler a fresh budget.
        DeferredRunResult? sameTick = harness.RunNextDue();
        Assert.NotNull(sameTick, "the carried work is still pending, so the naive driver returns a result");
        Assert.Equal(0, sameTick!.Value.Executed, "the shared per-tick budget is not bypassed by calling RunNextDue");
        Assert.True(sameTick.Value.BudgetExhausted, "the same-tick call reports the exhausted budget again");
        Assert.Equal(budget, calls, "no callback ran in the same-tick call");
        Assert.Equal(scheduled - budget, harness.Scheduler.PendingCount, "the carried work is untouched");

        DeferredRunResult resumed = harness.AdvanceFrame(1);
        Assert.Equal(budget, resumed.Executed, "the next tick starts with a fresh budget");
        Assert.Equal(budget * 2, calls, "the first carried batch ran on the next tick");

        DeferredRunResult tail = harness.AdvanceFrame(1);
        Assert.Equal(scheduled - budget * 2, tail.Executed, "the remaining two callbacks fit in the third tick's budget");
        Assert.False(tail.BudgetExhausted, "nothing is left due after the third tick");
        Assert.Equal(scheduled, calls, "every callback ran exactly once");
        Assert.Equal(0, harness.Scheduler.PendingCount, "the queue is empty");
    }

    private static PluginGeneration[] CreateGenerations(SchedulerHarness harness, string prefix, int count)
    {
        var generations = new PluginGeneration[count];
        for (int i = 0; i < count; i++)
        {
            var generation = new PluginGeneration(GenerationId.FromValue(prefix, i + 1), harness.Clock);
            generation.Enable();
            generations[i] = generation;
        }

        return generations;
    }

    private static void AssertWithinBudget(DeferredRunResult result, int budget, string where)
    {
        int dequeued = result.Executed + result.Cancelled + result.StaleGeneration + result.StaleEpoch + result.InvalidToken;
        Assert.True(dequeued <= budget, $"{where} dequeues {dequeued} entry/entries, at most the budget of {budget}");
    }
}
