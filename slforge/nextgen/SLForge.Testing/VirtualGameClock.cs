using SLForge.NextGen.Runtime.Scheduling;

namespace SLForge.Testing;

/// <summary>
/// Thin test-facing wrapper around the production <see cref="GameClock"/>. The
/// runtime clock remains the single owner of tick and monotonicity semantics; this
/// wrapper only records how the test moved time and adds advance-to-tick driving
/// so a scenario reads as "advance to tick N" rather than as arithmetic on deltas.
/// </summary>
public sealed class VirtualGameClock : IGameClock
{
    private readonly GameClock _clock;

    public VirtualGameClock(long initialTick = 0)
    {
        _clock = new GameClock(initialTick);
    }

    public long Tick => _clock.Tick;

    /// <summary>Number of <see cref="Advance"/> calls, including zero-delta calls.</summary>
    public int AdvanceCalls { get; private set; }

    /// <summary>Sum of all ticks passed to <see cref="Advance"/>.</summary>
    public long TotalAdvanced { get; private set; }

    public long Advance(long ticks)
    {
        var now = _clock.Advance(ticks);
        AdvanceCalls++;
        TotalAdvanced += ticks;
        return now;
    }

    public long Set(long tick) => _clock.Set(tick);

    /// <summary>Moves time forward to an absolute tick; a backward request is rejected.</summary>
    public long AdvanceTo(long tick)
    {
        var now = _clock.Tick;
        if (tick < now)
        {
            throw new ArgumentOutOfRangeException(nameof(tick), tick, $"The virtual clock is already at tick {now}.");
        }

        return Advance(tick - now);
    }
}
