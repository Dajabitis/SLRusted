namespace SLForge.SDK.Events;

/// <summary>Observed firearm reload and unload phases owned by one plugin generation.</summary>
internal sealed class ReloadChannels
{
    internal EventChannel<ReloadStartedEvent> StartedChannel { get; }
    internal EventChannel<ReloadCompletedEvent> CompletedChannel { get; }
    internal EventChannel<ReloadCancelledEvent> CancelledChannel { get; }

    internal ReloadChannels(
        EventChannel<ReloadStartedEvent> startedChannel,
        EventChannel<ReloadCompletedEvent> completedChannel,
        EventChannel<ReloadCancelledEvent> cancelledChannel)
    {
        StartedChannel = startedChannel;
        CompletedChannel = completedChannel;
        CancelledChannel = cancelledChannel;
    }

    internal bool HasSubscribers => StartedChannel.HasSubscribers || CompletedChannel.HasSubscribers
        || CancelledChannel.HasSubscribers;
}
