using System;
using System.Collections.Generic;

namespace SLForge.Testing;

/// <summary>One named position on a virtual clock.</summary>
/// <param name="Label">Caller-supplied unique label.</param>
/// <param name="Tick">Clock tick observed when the mark was recorded.</param>
public readonly record struct ClockMark(string Label, long Tick);

/// <summary>
/// Records named ticks while a <see cref="VirtualGameClock"/> is advanced. The helper
/// only observes and labels clock movement; it does not compute due ticks, order work,
/// or model the scheduler. It rejects duplicate labels and never moves the clock
/// backwards. Instances are not thread-safe.
/// </summary>
public sealed class VirtualClockTimeline
{
    private readonly VirtualGameClock _clock;
    private readonly List<ClockMark> _marks = new();
    private readonly Dictionary<string, long> _ticksByLabel = new(StringComparer.Ordinal);

    /// <summary>Creates a timeline over an existing virtual clock.</summary>
    /// <param name="clock">Clock whose ticks the timeline observes.</param>
    public VirtualClockTimeline(VirtualGameClock clock)
    {
        ArgumentNullException.ThrowIfNull(clock);
        _clock = clock;
    }

    /// <summary>The clock tick currently observed by the underlying clock.</summary>
    public long CurrentTick => _clock.Tick;

    /// <summary>Marks in the order they were recorded.</summary>
    public IReadOnlyList<ClockMark> Marks => _marks;

    /// <summary>Records the current clock tick under a new label.</summary>
    /// <param name="label">Unique, non-blank label.</param>
    public ClockMark Mark(string label)
    {
        EnsureUnusedLabel(label);
        return AddMark(label);
    }

    /// <summary>Advances the clock by <paramref name="delta"/> and marks the new tick.</summary>
    /// <param name="delta">Non-negative tick delta accepted by <see cref="VirtualGameClock.Advance"/>.</param>
    /// <param name="label">Unique, non-blank label.</param>
    public ClockMark AdvanceBy(long delta, string label)
    {
        EnsureUnusedLabel(label);
        _clock.Advance(delta);
        return AddMark(label);
    }

    /// <summary>Advances the clock to an absolute tick and marks it.</summary>
    /// <param name="tick">Target tick; must not be earlier than the current tick.</param>
    /// <param name="label">Unique, non-blank label.</param>
    public ClockMark AdvanceTo(long tick, string label)
    {
        EnsureUnusedLabel(label);
        _clock.AdvanceTo(tick);
        return AddMark(label);
    }

    /// <summary>Returns the tick recorded for a label.</summary>
    /// <exception cref="KeyNotFoundException">No mark with that label exists.</exception>
    public long TickAt(string label) =>
        TryGetTick(label, out var tick)
            ? tick
            : throw new KeyNotFoundException($"No timeline mark is named '{label}'.");

    /// <summary>Returns the tick distance from <paramref name="fromLabel"/> to <paramref name="toLabel"/>.</summary>
    /// <exception cref="KeyNotFoundException">Either label is unknown.</exception>
    public long Elapsed(string fromLabel, string toLabel) =>
        TickAt(toLabel) - TickAt(fromLabel);

    /// <summary>Reads a recorded tick without throwing.</summary>
    public bool TryGetTick(string label, out long tick)
    {
        ArgumentNullException.ThrowIfNull(label);
        return _ticksByLabel.TryGetValue(label, out tick);
    }

    private void EnsureUnusedLabel(string label)
    {
        if (string.IsNullOrWhiteSpace(label))
        {
            throw new ArgumentException("A timeline label must be non-blank.", nameof(label));
        }

        if (_ticksByLabel.ContainsKey(label))
        {
            throw new ArgumentException($"A timeline mark is already named '{label}'.", nameof(label));
        }
    }

    private ClockMark AddMark(string label)
    {
        var mark = new ClockMark(label, _clock.Tick);
        _ticksByLabel.Add(label, mark.Tick);
        _marks.Add(mark);
        return mark;
    }
}
