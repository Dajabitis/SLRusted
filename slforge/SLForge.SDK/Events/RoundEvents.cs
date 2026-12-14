namespace SLForge.SDK.Events;

/// <summary>A round started: the lobby ended and roles are about to be assigned. Informational only.</summary>
public sealed class RoundStartedEvent
{
    /// <summary>Simulation time of the round start.</summary>
    public double StartedAt { get; }

    internal RoundStartedEvent(double startedAt)
    {
        if (!double.IsFinite(startedAt) || startedAt < 0)
            throw new ArgumentOutOfRangeException(nameof(startedAt), "Round start time must be finite and non-negative");
        StartedAt = startedAt;
    }
}
