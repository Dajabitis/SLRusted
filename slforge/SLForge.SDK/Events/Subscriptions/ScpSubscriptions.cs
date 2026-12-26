namespace SLForge.SDK.Events;

/// <summary>Scp event subscriptions for the current plugin generation.</summary>
public sealed partial class ScpSubscriptions
{
    private readonly PluginEventSubscriptions events;

    internal ScpSubscriptions(PluginEventSubscriptions events) => this.events = events;

    /// <summary>Observe a committed SCP-914 item conversion.</summary>
    public IDisposable Scp914ItemOutcome(Action<Scp914ItemOutcomeEvent> handler, int priority = 0) =>
        events.Scp914ItemOutcomeChannel.Subscribe(handler, priority);

    /// <summary>Observe a committed SCP-049 conversion. This is informational only.</summary>
    public IDisposable Scp049ResurrectionCompleted(Action<Scp049ResurrectionCompletedEvent> handler, int priority = 0) =>
        events.Scp049ResurrectionCompletedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes when an SCP role ability is invoked. Informational only.</summary>
    public IDisposable AbilityUsed(Action<AbilityUsedEvent> handler, int priority = 0) =>
        events.AbilityUsedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to PocketDimensionCaptured events. Informational only.</summary>
    public IDisposable PocketDimensionCaptured(Action<PocketDimensionCapturedEvent> handler, int priority = 0) =>
        events.PocketDimensionCapturedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to PocketDimensionEscaped events. Informational only.</summary>
    public IDisposable PocketDimensionEscaped(Action<PocketDimensionEscapedEvent> handler, int priority = 0) =>
        events.PocketDimensionEscapedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to PocketDimensionFailed events. Informational only.</summary>
    public IDisposable PocketDimensionFailed(Action<PocketDimensionFailedEvent> handler, int priority = 0) =>
        events.PocketDimensionFailedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to Scp914Activated events. Informational only.</summary>
    public IDisposable Scp914Activated(Action<Scp914ActivatedEvent> handler, int priority = 0) =>
        events.Scp914ActivatedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to Scp914KnobChanged events. Informational only.</summary>
    public IDisposable Scp914KnobChanged(Action<Scp914KnobChangedEvent> handler, int priority = 0) =>
        events.Scp914KnobChangedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to Scp914CycleCompleted events. Informational only.</summary>
    public IDisposable Scp914CycleCompleted(Action<Scp914CycleCompletedEvent> handler, int priority = 0) =>
        events.Scp914CycleCompletedChannel.Subscribe(handler, priority);

}
