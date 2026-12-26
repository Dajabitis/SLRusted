namespace SLForge.SDK.Events;

/// <summary>Effect event subscriptions for the current plugin generation.</summary>
public sealed partial class EffectSubscriptions
{
    private readonly PluginEventSubscriptions events;

    internal EffectSubscriptions(PluginEventSubscriptions events) => this.events = events;

    /// <summary>Subscribes when an effect intensity changes. Informational only.</summary>
    public IDisposable EffectStateChanged(Action<EffectStateChangedEvent> handler, int priority = 0) =>
        events.EffectStateChangedChannel.Subscribe(handler, priority);

    /// <summary>A cancellable proposal; use the event setters to adjust a proposed application.</summary>
    public IDisposable BeforeCustomEffectApplied(Action<BeforeCustomEffectAppliedEvent> handler, int priority = 0) =>
        events.beforeCustomEffectAppliedHandlers.Subscribe(handler, priority);

    /// <summary>Subscribes to CustomEffectApplied events. Informational only.</summary>
    public IDisposable CustomEffectApplied(Action<CustomEffectAppliedEvent> handler, int priority = 0) =>
        events.CustomEffectAppliedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to CustomEffectRemoved events. Informational only.</summary>
    public IDisposable CustomEffectRemoved(Action<CustomEffectRemovedEvent> handler, int priority = 0) =>
        events.CustomEffectRemovedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to CustomEffectTicked events. Informational only.</summary>
    public IDisposable CustomEffectTicked(Action<CustomEffectTickedEvent> handler, int priority = 0) =>
        events.CustomEffectTickedChannel.Subscribe(handler, priority);

}
