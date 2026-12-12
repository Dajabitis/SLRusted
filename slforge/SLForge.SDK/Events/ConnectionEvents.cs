namespace SLForge.SDK.Events;

public sealed record ConnectionEvent(int ConnectionId);

public sealed class ConnectionOpeningEvent
{
    public int ConnectionId { get; }
    public bool IsCancelled { get; private set; }
    public ConnectionOpeningEvent(int connectionId, bool cancelled = false)
    {
        ConnectionId = connectionId;
        IsCancelled = cancelled;
    }
    public void Cancel() => IsCancelled = true;
}
