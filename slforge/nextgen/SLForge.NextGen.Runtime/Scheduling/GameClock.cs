using System;
using System.Threading;

namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Thread-safe deterministic <see cref="IGameClock"/> backed by an in-memory
/// monotonic tick counter. No wall clock, no timer, no dependency on the host
/// loop. The tick starts at the supplied initial value (zero by default).
/// </summary>
public sealed class GameClock : IGameClock
{
    private long _tick;

    public GameClock(long initialTick = 0)
    {
        if (initialTick < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(initialTick), initialTick, "The initial tick cannot be negative.");
        }

        _tick = initialTick;
    }

    /// <summary>The shared clock used by generations created without an explicit clock.</summary>
    public static GameClock Shared { get; } = new();

    public long Tick => Volatile.Read(ref _tick);

    public long Advance(long ticks)
    {
        if (ticks < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(ticks), ticks, "The game clock is monotonic; a negative advance is not allowed.");
        }

        return Interlocked.Add(ref _tick, ticks);
    }

    public long Set(long tick)
    {
        if (tick < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(tick), tick, "The game clock cannot be negative.");
        }

        while (true)
        {
            var current = Volatile.Read(ref _tick);
            if (tick < current)
            {
                throw new InvalidOperationException(
                    $"The game clock is monotonic; it is at tick {current} and cannot move back to {tick}.");
            }

            if (Interlocked.CompareExchange(ref _tick, tick, current) == current)
            {
                return tick;
            }
        }
    }
}
