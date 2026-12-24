using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;
using SLForge.Testing;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Exercises the Stage 2 <c>SLForge.Testing</c> scaffold against the production
/// <see cref="DeferredScheduler"/>. The harness only moves the injected clock and
/// calls the real scheduler, so these tests check the driver contract rather than
/// a second model of scheduling.
/// </summary>
public sealed class SlForgeTestingHarnessTests
{
    private static PluginGeneration Enable(SchedulerHarness harness)
    {
        var generation = new PluginGeneration(GenerationId.FromValue("alpha", 1), harness.Clock);
        generation.Enable();
        return generation;
    }

    [Test("Testing_Harness_AdvanceFrame_RunsOnlyWorkDueAtTheFrameTick")]
    public void Testing_Harness_AdvanceFrame_RunsOnlyWorkDueAtTheFrameTick()
    {
        var harness = new SchedulerHarness(initialTick: 10);
        var generation = Enable(harness);
        var calls = 0;
        harness.Scheduler.Schedule(generation, 4, () => calls++, label: "frame");

        var before = harness.AdvanceFrame(3);
        Assert.Equal(0, before.Executed, "work at tick 14 is not due at tick 13");
        Assert.Equal(0, calls, "the callback is not invoked early");
        Assert.Equal(13L, harness.Clock.Tick, "one frame advanced the clock by the requested delta");

        var at = harness.AdvanceFrame(1);
        Assert.Equal(1, at.Executed, "the tick-14 callback runs in the frame that reaches tick 14");
        Assert.Equal(1, calls, "the callback is invoked exactly once");
        Assert.Equal(4L, harness.Clock.TotalAdvanced, "total advanced ticks are tracked");
        Assert.Equal(2, harness.Clock.AdvanceCalls, "two frames were advanced");
    }

    [Test("Testing_Harness_RunNextDue_FollowsDueOrder_AndReturnsNullWhenIdle")]
    public void Testing_Harness_RunNextDue_FollowsDueOrder_AndReturnsNullWhenIdle()
    {
        var harness = new SchedulerHarness();
        var generation = Enable(harness);
        var order = new List<string>();
        harness.Scheduler.ScheduleAt(generation, 10, () => order.Add("late"), label: "late");
        harness.Scheduler.ScheduleAt(generation, 5, () => order.Add("early"), label: "early");

        var first = harness.RunNextDue();
        Assert.NotNull(first, "a pending entry produces a run");
        Assert.Equal(5L, harness.Clock.Tick, "the clock jumps to the earliest due tick");
        Assert.SequenceEqual(new[] { "early" }, order, "only the earliest entry executes");

        var second = harness.RunNextDue();
        Assert.NotNull(second, "the second entry is still pending");
        Assert.Equal(10L, harness.Clock.Tick, "the clock jumps to the next due tick");
        Assert.SequenceEqual(new[] { "early", "late" }, order, "the later entry executes second");

        Assert.Null(harness.RunNextDue(), "no pending work yields null");
        Assert.False(harness.HasPending, "the queue is empty");
        Assert.Equal(-1L, harness.Scheduler.NextDueTick, "the empty scheduler reports -1");
    }

    [Test("Testing_Harness_RepeatingWork_ReArmsWithoutCatchUpBurst")]
    public void Testing_Harness_RepeatingWork_ReArmsWithoutCatchUpBurst()
    {
        var harness = new SchedulerHarness();
        var generation = Enable(harness);
        var observed = new List<long>();
        harness.Scheduler.ScheduleRepeating(
            generation,
            intervalTicks: 5,
            callback: () => observed.Add(harness.Clock.Tick),
            initialDelayTicks: 5,
            label: "repeat");

        var first = harness.AdvanceFrame(5);
        Assert.Equal(1, first.Executed, "the initial delay fires at tick 5");
        var second = harness.AdvanceFrame(20);
        Assert.Equal(1, second.Executed, "a long frame runs repeating work once, not once per missed interval");
        Assert.SequenceEqual(new[] { 5L, 25L }, observed, "the second run happens at the frame tick, then re-arms");
        Assert.True(harness.HasPending, "the repeating handle remains pending");
        Assert.Equal(30L, harness.Scheduler.NextDueTick, "the next run is scheduled one interval after the late frame");
    }
}
