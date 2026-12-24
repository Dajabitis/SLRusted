using SLForge.NextGen.Runtime.Scheduling;

namespace SLForge.Testing;

/// <summary>
/// Deterministic driver for <see cref="DeferredScheduler"/>: pairs one
/// <see cref="VirtualGameClock"/>, one <see cref="RoundEpochSource"/> and one
/// scheduler, and offers explicit frame and next-due stepping. There are no
/// timers, threads or wall-clock reads. The harness never decides when callbacks
/// are due; it only advances the injected clock and asks the production scheduler
/// to run, so scheduling policy stays in the runtime.
/// </summary>
public sealed class SchedulerHarness
{
    public SchedulerHarness(
        long initialTick = 0,
        long initialSession = 0,
        long initialRound = 0,
        IDeferredTokenValidator? tokenValidator = null,
        int maxEntriesPerTick = DeferredScheduler.DefaultMaxEntriesPerTick)
    {
        Clock = new VirtualGameClock(initialTick);
        Epochs = new RoundEpochSource(initialSession, initialRound);
        Scheduler = new DeferredScheduler(Clock, Epochs, maxEntriesPerTick);
        Scheduler.TokenValidator = tokenValidator;
    }

    public VirtualGameClock Clock { get; }

    public RoundEpochSource Epochs { get; }

    public DeferredScheduler Scheduler { get; }

    /// <summary>Runs whatever is due at the current tick without moving time.</summary>
    public DeferredRunResult Pulse() => Scheduler.RunDue();

    /// <summary>
    /// Advances the clock by <paramref name="deltaTicks"/> and runs one pass. Work
    /// becomes due at the post-advance tick; repeating work re-arms relative to
    /// that tick, so one frame never produces a catch-up burst.
    /// </summary>
    public DeferredRunResult AdvanceFrame(long deltaTicks)
    {
        Clock.Advance(deltaTicks);
        return Scheduler.RunDue();
    }

    /// <summary>
    /// Moves the clock to the next pending due tick (never backwards) and runs one
    /// pass. Returns null when nothing is pending. A repeat that re-arms itself for
    /// a later tick is reported by the next call.
    /// </summary>
    public DeferredRunResult? RunNextDue()
    {
        var due = Scheduler.NextDueTick;
        if (due < 0)
        {
            return null;
        }

        if (due > Clock.Tick)
        {
            Clock.Set(due);
        }

        return Scheduler.RunDue();
    }

    public bool HasPending => Scheduler.PendingCount > 0;
}
