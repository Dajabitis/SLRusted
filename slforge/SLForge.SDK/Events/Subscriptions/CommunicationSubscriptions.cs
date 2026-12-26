namespace SLForge.SDK.Events;

/// <summary>Communication event subscriptions for the current plugin generation.</summary>
public sealed partial class CommunicationSubscriptions
{
    private readonly PluginEventSubscriptions events;

    internal CommunicationSubscriptions(PluginEventSubscriptions events) => this.events = events;

    /// <summary>Subscribes to LandlineUsed events. Informational only.</summary>
    public IDisposable LandlineUsed(Action<LandlineUsedEvent> handler, int priority = 0) =>
        events.LandlineUsedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to IntercomUsageStarted events. Informational only.</summary>
    public IDisposable IntercomUsageStarted(Action<IntercomUsageStartedEvent> handler, int priority = 0) =>
        events.IntercomUsageStartedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to IntercomUsageEnded events. Informational only.</summary>
    public IDisposable IntercomUsageEnded(Action<IntercomUsageEndedEvent> handler, int priority = 0) =>
        events.IntercomUsageEndedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to CassieAnnouncementQueued events. Informational only.</summary>
    public IDisposable CassieAnnouncementQueued(Action<CassieAnnouncementQueuedEvent> handler, int priority = 0) =>
        events.CassieAnnouncementQueuedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to VoiceChannelChanged events. Informational only.</summary>
    public IDisposable VoiceChannelChanged(Action<VoiceChannelChangedEvent> handler, int priority = 0) =>
        events.VoiceChannelChangedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to MuteFlagsChanged events. Informational only.</summary>
    public IDisposable MuteFlagsChanged(Action<MuteFlagsChangedEvent> handler, int priority = 0) =>
        events.MuteFlagsChangedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to VoiceStartedTransmitting events. Informational only.</summary>
    public IDisposable VoiceStartedTransmitting(Action<VoiceStartedTransmittingEvent> handler, int priority = 0) =>
        events.VoiceStartedTransmittingChannel.Subscribe(handler, priority);

}
