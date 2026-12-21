namespace SLForge.SDK.Events;

/// <summary>Observed firearm reload and unload phases owned by one plugin generation.</summary>
public sealed class ReloadSubscriptions
{
    internal EventChannel<ReloadStartedEvent> StartedChannel { get; }
    internal EventChannel<ReloadCompletedEvent> CompletedChannel { get; }
    internal EventChannel<ReloadCancelledEvent> CancelledChannel { get; }

    internal ReloadSubscriptions(
        EventChannel<ReloadStartedEvent> startedChannel,
        EventChannel<ReloadCompletedEvent> completedChannel,
        EventChannel<ReloadCancelledEvent> cancelledChannel)
    {
        StartedChannel = startedChannel;
        CompletedChannel = completedChannel;
        CancelledChannel = cancelledChannel;
    }

    /// <summary>Observes the start of a reload or unload.</summary>
    public IDisposable Started(Action<ReloadStartedEvent> handler, int priority = 0) =>
        StartedChannel.Subscribe(handler, priority);

    /// <summary>Observes a completed reload or unload.</summary>
    public IDisposable Completed(Action<ReloadCompletedEvent> handler, int priority = 0) =>
        CompletedChannel.Subscribe(handler, priority);

    /// <summary>Observes a cancelled reload or unload.</summary>
    public IDisposable Cancelled(Action<ReloadCancelledEvent> handler, int priority = 0) =>
        CancelledChannel.Subscribe(handler, priority);

    internal bool HasSubscribers => StartedChannel.HasSubscribers || CompletedChannel.HasSubscribers
        || CancelledChannel.HasSubscribers;
}
