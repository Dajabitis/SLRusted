namespace SLForge.SDK.Events;

/// <summary>Firearm event subscriptions for the current plugin generation.</summary>
public sealed partial class FirearmSubscriptions
{
    private readonly PluginEventSubscriptions events;

    internal FirearmSubscriptions(PluginEventSubscriptions events) => this.events = events;

    /// <summary>Observe a committed aim-state edge for the equipped firearm.</summary>
    public IDisposable FirearmAdsChanged(Action<FirearmAdsChangedEvent> handler, int priority = 0) =>
        events.FirearmAdsChangedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a firearm shot commits. Informational only.</summary>
    public IDisposable ShotFired(Action<ShotFiredEvent> handler, int priority = 0) =>
        events.ShotFiredChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a firearm's attachment code changes. Informational only.</summary>
    public IDisposable AttachmentChanged(Action<AttachmentChangedEvent> handler, int priority = 0) =>
        events.AttachmentChangedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to DryFired events. Informational only.</summary>
    public IDisposable DryFired(Action<DryFiredEvent> handler, int priority = 0) =>
        events.DryFiredChannel.Subscribe(handler, priority);

    public IDisposable ReloadStarted(Action<ReloadStartedEvent> handler, int priority = 0) =>
        events.Reload.StartedChannel.Subscribe(handler, priority);

    public IDisposable ReloadCompleted(Action<ReloadCompletedEvent> handler, int priority = 0) =>
        events.Reload.CompletedChannel.Subscribe(handler, priority);

    public IDisposable ReloadCancelled(Action<ReloadCancelledEvent> handler, int priority = 0) =>
        events.Reload.CancelledChannel.Subscribe(handler, priority);

}
