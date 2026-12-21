namespace SLForge.SDK.Events;

/// <summary>A registered connection lifecycle marker (opened/closed). Connection IDs are not durable player identity.</summary>
public sealed record ConnectionEvent(int ConnectionId)
{
    /// <summary>Connection ID (non-negative).</summary>
    public int ConnectionId { get; init; } = ConnectionId >= 0
        ? ConnectionId
        : throw new ArgumentOutOfRangeException(nameof(ConnectionId), "Connection ID must be non-negative");
}

/// <summary>
/// A Mirror connection is about to be registered. <see cref="Cancel"/> rejects it.
/// </summary>
public sealed class ConnectionOpeningEvent : ICancellableEvent
{
    /// <summary>Proposed connection ID (non-negative).</summary>
    public int ConnectionId { get; }
    public bool IsCancelled { get; private set; }
    public bool IsAllowed { get => !IsCancelled; set { if (!value) Cancel(); } }

    public ConnectionOpeningEvent(int connectionId, bool cancelled = false)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        IsCancelled = cancelled;
    }

    public void Cancel() => IsCancelled = true;

    internal void RestoreState(bool cancelled) => IsCancelled = cancelled;
}
