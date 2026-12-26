namespace SLForge.SDK.Events;

/// <summary>Facility event subscriptions for the current plugin generation.</summary>
public sealed partial class FacilitySubscriptions
{
    private readonly PluginEventSubscriptions events;

    internal FacilitySubscriptions(PluginEventSubscriptions events) => this.events = events;

    /// <summary>Subscribes after a door interaction toggles the door. Informational only.</summary>
    public IDisposable DoorInteracted(Action<DoorInteractedEvent> handler, int priority = 0) =>
        events.DoorInteractedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after an elevator is used successfully. Informational only.</summary>
    public IDisposable ElevatorUsed(Action<ElevatorUsedEvent> handler, int priority = 0) =>
        events.ElevatorUsedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a locker chamber toggles. Informational only.</summary>
    public IDisposable LockerToggled(Action<LockerToggledEvent> handler, int priority = 0) =>
        events.LockerToggledChannel.Subscribe(handler, priority);

    /// <summary>Subscribes when the warhead countdown starts. Informational only.</summary>
    public IDisposable WarheadStarted(Action<WarheadStartedEvent> handler, int priority = 0) =>
        events.WarheadStartedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes when the warhead detonates. Informational only.</summary>
    public IDisposable WarheadDetonated(Action<WarheadDetonatedEvent> handler, int priority = 0) =>
        events.WarheadDetonatedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a generator's activation starts via its switch. Informational only.</summary>
    public IDisposable GeneratorStarted(Action<GeneratorStartedEvent> handler, int priority = 0) =>
        events.GeneratorStartedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a generator reaches the engaged state. Informational only.</summary>
    public IDisposable GeneratorEngaged(Action<GeneratorEngagedEvent> handler, int priority = 0) =>
        events.GeneratorEngagedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a Tesla gate's windup completes against its target. Informational only.</summary>
    public IDisposable TeslaShocked(Action<TeslaShockedEvent> handler, int priority = 0) =>
        events.TeslaShockedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes when the decontamination controller crosses a phase boundary. Informational only.</summary>
    public IDisposable DecontaminationPhaseChanged(Action<DecontaminationPhaseChangedEvent> handler, int priority = 0) =>
        events.DecontaminationPhaseChangedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to AdminToyInteracted events. Informational only.</summary>
    public IDisposable AdminToyInteracted(Action<AdminToyInteractedEvent> handler, int priority = 0) =>
        events.AdminToyInteractedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after a stock audio log begins a new playback. Does not report join replay.</summary>
    public IDisposable AudioLogPlaybackStarted(Action<AudioLogPlaybackStartedEvent> handler, int priority = 0) =>
        events.AudioLogPlaybackStartedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to WarheadCancelled events. Informational only.</summary>
    public IDisposable WarheadCancelled(Action<WarheadCancelledEvent> handler, int priority = 0) =>
        events.WarheadCancelledChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to WarheadLeverToggled events. Informational only.</summary>
    public IDisposable WarheadLeverToggled(Action<WarheadLeverToggledEvent> handler, int priority = 0) =>
        events.WarheadLeverToggledChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to GeneratorUnlocked events. Informational only.</summary>
    public IDisposable GeneratorUnlocked(Action<GeneratorUnlockedEvent> handler, int priority = 0) =>
        events.GeneratorUnlockedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to GeneratorDoorToggled events. Informational only.</summary>
    public IDisposable GeneratorDoorToggled(Action<GeneratorDoorToggledEvent> handler, int priority = 0) =>
        events.GeneratorDoorToggledChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to GeneratorActivationStopped events. Informational only.</summary>
    public IDisposable GeneratorActivationStopped(Action<GeneratorActivationStoppedEvent> handler, int priority = 0) =>
        events.GeneratorActivationStoppedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to WarheadPanelUnlocked events. Informational only.</summary>
    public IDisposable WarheadPanelUnlocked(Action<WarheadPanelUnlockedEvent> handler, int priority = 0) =>
        events.WarheadPanelUnlockedChannel.Subscribe(handler, priority);

}
