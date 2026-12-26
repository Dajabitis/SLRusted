namespace SLForge.SDK.Events;

/// <summary>Inventory event subscriptions for the current plugin generation.</summary>
public sealed partial class InventorySubscriptions
{
    private readonly PluginEventSubscriptions events;

    internal InventorySubscriptions(PluginEventSubscriptions events) => this.events = events;

    /// <summary>Subscribes after a pickup transfer completes. Informational only.</summary>
    public IDisposable ItemPickedUp(Action<ItemPickedUpEvent> handler, int priority = 0) =>
        events.ItemPickedUpChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after an item leaves the inventory as a ground pickup. Informational only.</summary>
    public IDisposable ItemDropped(Action<ItemDroppedEvent> handler, int priority = 0) =>
        events.ItemDroppedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after the held item changes. Informational only.</summary>
    public IDisposable ItemSelected(Action<ItemSelectedEvent> handler, int priority = 0) =>
        events.ItemSelectedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after an item is destroyed without a pickup. Informational only.</summary>
    public IDisposable ItemRemoved(Action<ItemRemovedEvent> handler, int priority = 0) =>
        events.ItemRemovedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to ThrowableThrown events. Informational only.</summary>
    public IDisposable ThrowableThrown(Action<ThrowableThrownEvent> handler, int priority = 0) =>
        events.ThrowableThrownChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to GrenadeExploded events. Informational only.</summary>
    public IDisposable GrenadeExploded(Action<GrenadeExplodedEvent> handler, int priority = 0) =>
        events.GrenadeExplodedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to JailbirdAttacked events. Informational only.</summary>
    public IDisposable JailbirdAttacked(Action<JailbirdAttackedEvent> handler, int priority = 0) =>
        events.JailbirdAttackedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to JailbirdExploded events. Informational only.</summary>
    public IDisposable JailbirdExploded(Action<JailbirdExplodedEvent> handler, int priority = 0) =>
        events.JailbirdExplodedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to MicroHidExploded events. Informational only.</summary>
    public IDisposable MicroHidExploded(Action<MicroHidExplodedEvent> handler, int priority = 0) =>
        events.MicroHidExplodedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to MicroHidWindDown events. Informational only.</summary>
    public IDisposable MicroHidWindDown(Action<MicroHidWindDownEvent> handler, int priority = 0) =>
        events.MicroHidWindDownChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to RadioToggled events. Informational only.</summary>
    public IDisposable RadioToggled(Action<RadioToggledEvent> handler, int priority = 0) =>
        events.RadioToggledChannel.Subscribe(handler, priority);

    public IDisposable ItemUseStarted(Action<ItemUseStartedEvent> handler, int priority = 0) =>
        events.ItemUse.StartedChannel.Subscribe(handler, priority);

    public IDisposable ItemUseActivated(Action<ItemUseActivatedEvent> handler, int priority = 0) =>
        events.ItemUse.ActivatedChannel.Subscribe(handler, priority);

    public IDisposable ItemUseCompleted(Action<ItemUseCompletedEvent> handler, int priority = 0) =>
        events.ItemUse.CompletedChannel.Subscribe(handler, priority);

    public IDisposable ItemUseCancelled(Action<ItemUseCancelledEvent> handler, int priority = 0) =>
        events.ItemUse.CancelledChannel.Subscribe(handler, priority);

}
