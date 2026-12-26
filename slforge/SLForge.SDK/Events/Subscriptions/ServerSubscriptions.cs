namespace SLForge.SDK.Events;

/// <summary>Server event subscriptions for the current plugin generation.</summary>
public sealed partial class ServerSubscriptions
{
    private readonly PluginEventSubscriptions events;

    internal ServerSubscriptions(PluginEventSubscriptions events) => this.events = events;

    /// <summary>Subscribes before a connection is registered; staged cancel rules like <see cref="BeforeDamage"/>.</summary>
    public IDisposable ConnectionOpening(Action<ConnectionOpeningEvent> handler, int priority = 0) =>
        events.connectionOpeningHandlers.Subscribe(handler, priority);

    /// <summary>Subscribes after a connection is registered. Informational only.</summary>
    public IDisposable ConnectionOpened(Action<ConnectionEvent> handler, int priority = 0) =>
        events.ConnectionOpenedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a registered connection is removed. Informational only.</summary>
    public IDisposable ConnectionClosed(Action<ConnectionEvent> handler, int priority = 0) =>
        events.ConnectionClosedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes when a round starts (after assignment). Informational only.</summary>
    public IDisposable RoundStarted(Action<RoundStartedEvent> handler, int priority = 0) =>
        events.RoundStartedChannel.Subscribe(handler, priority);

    /// <summary>Observes the first lobby entry for a committed live scene. No replay or cancellation.</summary>
    public IDisposable WaitingForPlayersEntered(Action<WaitingForPlayersEnteredEvent> handler, int priority = 0) =>
        events.WaitingForPlayersEnteredChannel.Subscribe(handler, priority);

    /// <summary>Subscribes when a round finishes. Informational only.</summary>
    public IDisposable RoundEnded(Action<RoundEndedEvent> handler, int priority = 0) =>
        events.RoundEndedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a respawn wave executes. Informational only.</summary>
    public IDisposable WaveSpawned(Action<WaveSpawnedEvent> handler, int priority = 0) =>
        events.WaveSpawnedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to RoundRestartRequested events. Informational only.</summary>
    public IDisposable RoundRestartRequested(Action<RoundRestartRequestedEvent> handler, int priority = 0) =>
        events.RoundRestartRequestedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to RoundRestarted events. Informational only.</summary>
    public IDisposable RoundRestarted(Action<RoundRestartedEvent> handler, int priority = 0) =>
        events.RoundRestartedChannel.Subscribe(handler, priority);

}
