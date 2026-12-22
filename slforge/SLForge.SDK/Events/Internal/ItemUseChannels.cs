namespace SLForge.SDK.Events;

/// <summary>Observed item-use phases. Tokens are disposable and the generation retires all of them on unload.</summary>
internal sealed class ItemUseChannels
{
    internal EventChannel<ItemUseStartedEvent> StartedChannel { get; }
    internal EventChannel<ItemUseActivatedEvent> ActivatedChannel { get; }
    internal EventChannel<ItemUseCompletedEvent> CompletedChannel { get; }
    internal EventChannel<ItemUseCancelledEvent> CancelledChannel { get; }

    internal ItemUseChannels(
        EventChannel<ItemUseStartedEvent> startedChannel,
        EventChannel<ItemUseActivatedEvent> activatedChannel,
        EventChannel<ItemUseCompletedEvent> completedChannel,
        EventChannel<ItemUseCancelledEvent> cancelledChannel)
    {
        StartedChannel = startedChannel;
        ActivatedChannel = activatedChannel;
        CompletedChannel = completedChannel;
        CancelledChannel = cancelledChannel;
    }

    internal bool HasSubscribers => StartedChannel.HasSubscribers || ActivatedChannel.HasSubscribers
        || CompletedChannel.HasSubscribers || CancelledChannel.HasSubscribers;
}
