namespace SLForge.SDK.Events;

/// <summary>Optional experimental typed item-use facet. Providers implementing only IPluginEvents need not supply it.</summary>
public interface IItemUseEventSource
{
    /// <summary>Event subscriptions belonging to this plugin generation.</summary>
    ItemUseSubscriptions ItemUse { get; }
}

/// <summary>Observed item-use phases. Tokens are disposable and the generation retires all of them on unload.</summary>
public sealed class ItemUseSubscriptions
{
    internal EventChannel<ItemUseStartedEvent> StartedChannel { get; }
    internal EventChannel<ItemUseActivatedEvent> ActivatedChannel { get; }
    internal EventChannel<ItemUseCompletedEvent> CompletedChannel { get; }
    internal EventChannel<ItemUseCancelledEvent> CancelledChannel { get; }

    internal ItemUseSubscriptions(Action publishInterest)
    {
        StartedChannel = new(publishInterest);
        ActivatedChannel = new(publishInterest);
        CompletedChannel = new(publishInterest);
        CancelledChannel = new(publishInterest);
    }

    /// <summary>Observes the start of item use.</summary>
    public IDisposable Started(Action<ItemUseStartedEvent> handler, int priority = 0) =>
        StartedChannel.Subscribe(handler, priority);

    /// <summary>Observes the item activation.</summary>
    public IDisposable Activated(Action<ItemUseActivatedEvent> handler, int priority = 0) =>
        ActivatedChannel.Subscribe(handler, priority);

    /// <summary>Observes completed item use.</summary>
    public IDisposable Completed(Action<ItemUseCompletedEvent> handler, int priority = 0) =>
        CompletedChannel.Subscribe(handler, priority);

    /// <summary>Observes cancelled item use.</summary>
    public IDisposable Cancelled(Action<ItemUseCancelledEvent> handler, int priority = 0) =>
        CancelledChannel.Subscribe(handler, priority);

    internal bool HasSubscribers => StartedChannel.HasSubscribers || ActivatedChannel.HasSubscribers
        || CompletedChannel.HasSubscribers || CancelledChannel.HasSubscribers;

    internal void Clear()
    {
        StartedChannel.Clear();
        ActivatedChannel.Clear();
        CompletedChannel.Clear();
        CancelledChannel.Clear();
    }
}
