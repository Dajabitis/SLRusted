namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Deterministic, injectable game clock. All values are monotonic ticks; no
/// member reads the wall clock. The clock is only advanced by
/// <see cref="Advance"/> and <see cref="Set"/>; both are intended for the game
/// loop owner thread (tests may drive them from their own thread).
/// </summary>
public interface IGameClock
{
    /// <summary>Current tick. Starts at zero and never decreases except through <see cref="Set"/>.</summary>
    long Tick { get; }

    /// <summary>Advances the clock by <paramref name="ticks"/>; negative values are rejected.</summary>
    long Advance(long ticks);

    /// <summary>Moves the clock to <paramref name="tick"/>; moving backwards is rejected.</summary>
    long Set(long tick);
}
