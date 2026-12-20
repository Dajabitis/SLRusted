namespace SLForge.SDK.Events;

/// <summary>Typed event subscriptions owned by one plugin instance/generation.</summary>
public interface IPluginEvents
{
    /// <summary>Observes an SDK notification. Higher priorities run first; dispose the token to unsubscribe.</summary>
    IDisposable Subscribe<T>(PluginNotification<T> notification, Action<T> handler, int priority = 0) =>
        throw new NotSupportedException("This event source does not support declared notifications.");

    /// <summary>Observe a committed SCP-914 item conversion. Older hosts do not emit this optional event.</summary>
    IDisposable Scp914ItemOutcome(Action<Scp914ItemOutcomeEvent> handler, int priority = 0) =>
        throw new NotSupportedException("This event source does not support SCP-914 item outcomes.");
    /// <summary>Observe a committed aim-state edge. Older hosts do not emit this optional event.</summary>
    IDisposable FirearmAdsChanged(Action<FirearmAdsChangedEvent> handler, int priority = 0) =>
        throw new NotSupportedException("This event source does not support firearm ADS outcomes.");
    /// <summary>Observe a committed SCP-049 conversion. This is informational only.</summary>
    IDisposable Scp049ResurrectionCompleted(Action<Scp049ResurrectionCompletedEvent> handler, int priority = 0) =>
        throw new NotSupportedException("This event source does not support SCP-049 resurrection outcomes.");
    /// <summary>Scoped player lifecycle callbacks and synchronous staged decisions.</summary>
    PlayerSubscriptions Player { get; }

    /// <summary>
    /// Subscribes to completed role assignments. Higher priority runs first; ties keep
    /// registration order. The returned token unsubscribes. All subscriptions die with
    /// the plugin instance on unload/reload, and the legacy
    /// <see cref="Plugin.OnRoleChanged"/> override runs after typed handlers of the same plugin.
    /// </summary>
    IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0);

    /// <summary>Subscribes to players being added (before authentication). Same lifetime/priority rules as <see cref="RoleChanged"/>; typed handlers run before the legacy virtual.</summary>
    IDisposable PlayerAdded(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>Subscribes to players becoming ready (joined). Same rules as <see cref="PlayerAdded"/>.</summary>
    IDisposable PlayerJoined(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>Subscribes to players about to be removed. Same rules as <see cref="PlayerAdded"/>.</summary>
    IDisposable PlayerLeaving(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>
    /// Subscribes before damage commits, with the same staged mutation rules as the
    /// legacy virtual: handlers of one plugin share one args instance in priority
    /// order, then the virtual runs; invalid mutations discard only that plugin's step.
    /// </summary>
    IDisposable BeforeDamage(Action<BeforeDamageEvent> handler, int priority = 0);

    /// <summary>Subscribes before a role assignment commits. Same staged rules as <see cref="BeforeDamage"/>.</summary>
    IDisposable BeforeRoleChange(Action<BeforeRoleChangeEvent> handler, int priority = 0);

    /// <summary>Subscribes after a player dies through the damage pipeline. Informational only.</summary>
    IDisposable PlayerDied(Action<PlayerDiedEvent> handler, int priority = 0);

    /// <summary>Subscribes after health increases through the central add-health path. Informational only.</summary>
    IDisposable PlayerHealed(Action<PlayerHealedEvent> handler, int priority = 0);

    /// <summary>Subscribes when an effect intensity changes. Informational only.</summary>
    IDisposable EffectStateChanged(Action<EffectStateChangedEvent> handler, int priority = 0);

    /// <summary>Subscribes before a connection is registered; staged cancel rules like <see cref="BeforeDamage"/>. Typed handlers run before the legacy virtual.</summary>
    IDisposable ConnectionOpening(Action<ConnectionOpeningEvent> handler, int priority = 0);

    /// <summary>Subscribes after a connection is registered. Informational only.</summary>
    IDisposable ConnectionOpened(Action<ConnectionEvent> handler, int priority = 0);

    /// <summary>Subscribes after a registered connection is removed. Informational only.</summary>
    IDisposable ConnectionClosed(Action<ConnectionEvent> handler, int priority = 0);

    /// <summary>Subscribes after a pickup transfer completes. Informational only.</summary>
    IDisposable ItemPickedUp(Action<ItemPickedUpEvent> handler, int priority = 0);

    /// <summary>Subscribes after an item leaves the inventory as a ground pickup. Informational only.</summary>
    IDisposable ItemDropped(Action<ItemDroppedEvent> handler, int priority = 0);

    /// <summary>Subscribes after the held item changes. Informational only.</summary>
    IDisposable ItemSelected(Action<ItemSelectedEvent> handler, int priority = 0);

    /// <summary>Subscribes after an item is destroyed without a pickup. Informational only.</summary>
    IDisposable ItemRemoved(Action<ItemRemovedEvent> handler, int priority = 0);

    /// <summary>Typed item-use subscriptions owned by this plugin generation.</summary>
    ItemUseSubscriptions ItemUse => throw new NotSupportedException("This event source does not offer grouped item-use subscriptions.");

    /// <inheritdoc cref="ItemUseSubscriptions.Started"/>
    IDisposable ItemUseStarted(Action<ItemUseStartedEvent> handler, int priority = 0) => ItemUse.Started(handler, priority);

    /// <inheritdoc cref="ItemUseSubscriptions.Activated"/>
    IDisposable ItemUseActivated(Action<ItemUseActivatedEvent> handler, int priority = 0) => ItemUse.Activated(handler, priority);

    /// <inheritdoc cref="ItemUseSubscriptions.Completed"/>
    IDisposable ItemUseCompleted(Action<ItemUseCompletedEvent> handler, int priority = 0) => ItemUse.Completed(handler, priority);

    /// <inheritdoc cref="ItemUseSubscriptions.Cancelled"/>
    IDisposable ItemUseCancelled(Action<ItemUseCancelledEvent> handler, int priority = 0) => ItemUse.Cancelled(handler, priority);

    /// <summary>Subscribes after a firearm shot commits. Informational only.</summary>
    IDisposable ShotFired(Action<ShotFiredEvent> handler, int priority = 0);

    /// <summary>Subscribes after a firearm's attachment code changes. Informational only.</summary>
    IDisposable AttachmentChanged(Action<AttachmentChangedEvent> handler, int priority = 0);

    /// <summary>Typed firearm reload/unload subscriptions owned by this plugin generation.</summary>
    ReloadSubscriptions Reload => throw new NotSupportedException("This event source does not offer grouped reload subscriptions.");

    /// <inheritdoc cref="ReloadSubscriptions.Started"/>
    IDisposable ReloadStarted(Action<ReloadStartedEvent> handler, int priority = 0) => Reload.Started(handler, priority);

    /// <inheritdoc cref="ReloadSubscriptions.Completed"/>
    IDisposable ReloadCompleted(Action<ReloadCompletedEvent> handler, int priority = 0) => Reload.Completed(handler, priority);

    /// <inheritdoc cref="ReloadSubscriptions.Cancelled"/>
    IDisposable ReloadCancelled(Action<ReloadCancelledEvent> handler, int priority = 0) => Reload.Cancelled(handler, priority);

    /// <summary>Subscribes after a door interaction toggles the door. Informational only.</summary>
    IDisposable DoorInteracted(Action<DoorInteractedEvent> handler, int priority = 0);

    /// <summary>Subscribes after an elevator is used successfully. Informational only.</summary>
    IDisposable ElevatorUsed(Action<ElevatorUsedEvent> handler, int priority = 0);

    /// <summary>Subscribes after a locker chamber toggles. Informational only.</summary>
    IDisposable LockerToggled(Action<LockerToggledEvent> handler, int priority = 0);

    /// <summary>Subscribes when a round starts (after assignment). Informational only.</summary>
    IDisposable RoundStarted(Action<RoundStartedEvent> handler, int priority = 0);
    /// <summary>Observes the first lobby entry for a committed live scene. No replay or cancellation.</summary>
    IDisposable WaitingForPlayersEntered(Action<WaitingForPlayersEnteredEvent> handler, int priority = 0) =>
        throw new NotSupportedException("This event provider does not support lobby-entry notifications");

    /// <summary>Subscribes when a round finishes. Informational only.</summary>
    IDisposable RoundEnded(Action<RoundEndedEvent> handler, int priority = 0);

    /// <summary>Subscribes after a respawn wave executes. Informational only.</summary>
    IDisposable WaveSpawned(Action<WaveSpawnedEvent> handler, int priority = 0);

    /// <summary>Subscribes when the warhead countdown starts. Informational only.</summary>
    IDisposable WarheadStarted(Action<WarheadStartedEvent> handler, int priority = 0);

    /// <summary>Subscribes when the warhead detonates. Informational only.</summary>
    IDisposable WarheadDetonated(Action<WarheadDetonatedEvent> handler, int priority = 0);

    /// <summary>Subscribes when an SCP role ability is invoked. Informational only.</summary>
    IDisposable AbilityUsed(Action<AbilityUsedEvent> handler, int priority = 0);

    /// <summary>Subscribes after a generator's activation starts via its switch. Informational only.</summary>
    IDisposable GeneratorStarted(Action<GeneratorStartedEvent> handler, int priority = 0);

    /// <summary>Subscribes after a generator reaches the engaged state. Informational only.</summary>
    IDisposable GeneratorEngaged(Action<GeneratorEngagedEvent> handler, int priority = 0);

    /// <summary>Subscribes after a Tesla gate's windup completes against its target. Informational only.</summary>
    IDisposable TeslaShocked(Action<TeslaShockedEvent> handler, int priority = 0);

    /// <summary>Subscribes when the decontamination controller crosses a phase boundary. Informational only.</summary>
    IDisposable DecontaminationPhaseChanged(Action<DecontaminationPhaseChangedEvent> handler, int priority = 0);
    /// <summary>Subscribes to PlayerEscaped events. Informational only.</summary>
    IDisposable PlayerEscaped(Action<PlayerEscapedEvent> handler, int priority = 0);
    /// <summary>Subscribes to PlayerTeleported events. Informational only.</summary>
    IDisposable PlayerTeleported(Action<PlayerTeleportedEvent> handler, int priority = 0);
    /// <summary>Subscribes to AdminToyInteracted events. Informational only.</summary>
    IDisposable AdminToyInteracted(Action<AdminToyInteractedEvent> handler, int priority = 0);
    /// <summary>Subscribes after a stock audio log begins a new playback. Does not report join replay.</summary>
    IDisposable AudioLogPlaybackStarted(Action<AudioLogPlaybackStartedEvent> handler, int priority = 0) =>
        throw new NotSupportedException("This event provider does not support audio log playback notifications");

    /// <summary>Subscribes to LandlineUsed events. Informational only.</summary>
    IDisposable LandlineUsed(Action<LandlineUsedEvent> handler, int priority = 0);
    /// <summary>Subscribes to PocketDimensionCaptured events. Informational only.</summary>
    IDisposable PocketDimensionCaptured(Action<PocketDimensionCapturedEvent> handler, int priority = 0);
    /// <summary>Subscribes to PocketDimensionEscaped events. Informational only.</summary>
    IDisposable PocketDimensionEscaped(Action<PocketDimensionEscapedEvent> handler, int priority = 0);
    /// <summary>Subscribes to PocketDimensionFailed events. Informational only.</summary>
    IDisposable PocketDimensionFailed(Action<PocketDimensionFailedEvent> handler, int priority = 0);
    /// <summary>Subscribes to IntercomUsageStarted events. Informational only.</summary>
    IDisposable IntercomUsageStarted(Action<IntercomUsageStartedEvent> handler, int priority = 0);
    /// <summary>Subscribes to IntercomUsageEnded events. Informational only.</summary>
    IDisposable IntercomUsageEnded(Action<IntercomUsageEndedEvent> handler, int priority = 0);
    /// <summary>Subscribes to Scp914Activated events. Informational only.</summary>
    IDisposable Scp914Activated(Action<Scp914ActivatedEvent> handler, int priority = 0);
    /// <summary>Subscribes to ThrowableThrown events. Informational only.</summary>
    IDisposable ThrowableThrown(Action<ThrowableThrownEvent> handler, int priority = 0);
    /// <summary>Subscribes to WarheadCancelled events. Informational only.</summary>
    IDisposable WarheadCancelled(Action<WarheadCancelledEvent> handler, int priority = 0);
    /// <summary>Subscribes to PlayerHandcuffed events. Informational only.</summary>
    IDisposable PlayerHandcuffed(Action<PlayerHandcuffedEvent> handler, int priority = 0);
    /// <summary>Subscribes to PlayerHandcuffsRemoved events. Informational only.</summary>
    IDisposable PlayerHandcuffsRemoved(Action<PlayerHandcuffsRemovedEvent> handler, int priority = 0);
    /// <summary>Subscribes to CassieAnnouncementQueued events. Informational only.</summary>
    IDisposable CassieAnnouncementQueued(Action<CassieAnnouncementQueuedEvent> handler, int priority = 0);
    /// <summary>Subscribes to SpectatingTargetChanged events. Informational only.</summary>
    IDisposable SpectatingTargetChanged(Action<SpectatingTargetChangedEvent> handler, int priority = 0);
    /// <summary>Subscribes to RadioToggled events. Informational only.</summary>
    IDisposable RadioToggled(Action<RadioToggledEvent> handler, int priority = 0);
    /// <summary>Subscribes to WarheadLeverToggled events. Informational only.</summary>
    IDisposable WarheadLeverToggled(Action<WarheadLeverToggledEvent> handler, int priority = 0);
    /// <summary>Subscribes to GeneratorUnlocked events. Informational only.</summary>
    IDisposable GeneratorUnlocked(Action<GeneratorUnlockedEvent> handler, int priority = 0);
    /// <summary>Subscribes to GeneratorDoorToggled events. Informational only.</summary>
    IDisposable GeneratorDoorToggled(Action<GeneratorDoorToggledEvent> handler, int priority = 0);
    /// <summary>Subscribes to GeneratorActivationStopped events. Informational only.</summary>
    IDisposable GeneratorActivationStopped(Action<GeneratorActivationStoppedEvent> handler, int priority = 0);
    /// <summary>Subscribes to VoiceChannelChanged events. Informational only.</summary>
    IDisposable VoiceChannelChanged(Action<VoiceChannelChangedEvent> handler, int priority = 0);
    /// <summary>Subscribes to MuteFlagsChanged events. Informational only.</summary>
    IDisposable MuteFlagsChanged(Action<MuteFlagsChangedEvent> handler, int priority = 0);
    /// <summary>Subscribes to RoundRestartRequested events. Informational only.</summary>
    IDisposable RoundRestartRequested(Action<RoundRestartRequestedEvent> handler, int priority = 0);
    /// <summary>Subscribes to RoundRestarted events. Informational only.</summary>
    IDisposable RoundRestarted(Action<RoundRestartedEvent> handler, int priority = 0);
    /// <summary>Subscribes to Scp914KnobChanged events. Informational only.</summary>
    IDisposable Scp914KnobChanged(Action<Scp914KnobChangedEvent> handler, int priority = 0);
    /// <summary>Subscribes to GrenadeExploded events. Informational only.</summary>
    IDisposable GrenadeExploded(Action<GrenadeExplodedEvent> handler, int priority = 0);
    /// <summary>Subscribes to JailbirdAttacked events. Informational only.</summary>
    IDisposable JailbirdAttacked(Action<JailbirdAttackedEvent> handler, int priority = 0);
    /// <summary>Subscribes to JailbirdExploded events. Informational only.</summary>
    IDisposable JailbirdExploded(Action<JailbirdExplodedEvent> handler, int priority = 0);
    /// <summary>Subscribes to Scp914CycleCompleted events. Informational only.</summary>
    IDisposable Scp914CycleCompleted(Action<Scp914CycleCompletedEvent> handler, int priority = 0);
    /// <summary>Subscribes to WarheadPanelUnlocked events. Informational only.</summary>
    IDisposable WarheadPanelUnlocked(Action<WarheadPanelUnlockedEvent> handler, int priority = 0);
    /// <summary>Subscribes to VoiceStartedTransmitting events. Informational only.</summary>
    IDisposable VoiceStartedTransmitting(Action<VoiceStartedTransmittingEvent> handler, int priority = 0);
    /// <summary>Subscribes to DryFired events. Informational only.</summary>
    IDisposable DryFired(Action<DryFiredEvent> handler, int priority = 0);
    /// <summary>Subscribes to MicroHidExploded events. Informational only.</summary>
    IDisposable MicroHidExploded(Action<MicroHidExplodedEvent> handler, int priority = 0);
    /// <summary>Subscribes to MicroHidWindDown events. Informational only.</summary>
    IDisposable MicroHidWindDown(Action<MicroHidWindDownEvent> handler, int priority = 0);
    /// <summary>A cancellable proposal; use the event setters to adjust a proposed application.</summary>
    IDisposable BeforeCustomEffectApplied(Action<BeforeCustomEffectAppliedEvent> handler, int priority = 0);
    /// <summary>Subscribes to CustomEffectApplied events. Informational only.</summary>
    IDisposable CustomEffectApplied(Action<CustomEffectAppliedEvent> handler, int priority = 0);
    /// <summary>Subscribes to CustomEffectRemoved events. Informational only.</summary>
    IDisposable CustomEffectRemoved(Action<CustomEffectRemovedEvent> handler, int priority = 0);
    /// <summary>Subscribes to CustomEffectTicked events. Informational only.</summary>
    IDisposable CustomEffectTicked(Action<CustomEffectTickedEvent> handler, int priority = 0);
}

internal interface IGenerationEventChannel
{
    void Clear();
}

/// <summary>
/// One event's subscription list with copy-on-write dispatch.
/// The sorted handler array is rebuilt only when subscriptions change and is
/// published with a volatile write; dispatch reads it lock-free, so the hot
/// path performs no allocation, sorting or locking. Each entry carries a
/// lease: dispatch increments the in-flight count before invoking and
/// re-checks disposal, while Dispose/Clear marks the entry disposed and
/// (from a thread that is not itself dispatching this channel) waits for
/// in-flight invocations to finish. A handler therefore never *starts*
/// after its token was disposed or its generation cleared, on any thread.
/// Subscribing during dispatch is safe and takes effect from the next
/// dispatch. Nested dispatch of the same channel on the same thread is
/// rejected through the error callback instead of recursing.
/// </summary>
internal sealed class EventChannel<T>(Action? onChanged = null) : IGenerationEventChannel
{
    sealed class Entry(Action<T> handler, int priority, long sequence)
    {
        public Action<T> Handler { get; } = handler;
        public int Priority { get; } = priority;
        public long Sequence { get; } = sequence;
        public int Disposed;
        public int InFlight;
    }

    readonly object gate = new();
    readonly List<Entry> entries = new();
    volatile Entry[] snapshot = Array.Empty<Entry>();
    long sequence;
    bool stopped;

    [ThreadStatic]
    static int dispatchDepth;

    public IDisposable Subscribe(Action<T> handler, int priority)
    {
        ArgumentNullException.ThrowIfNull(handler);
        Entry entry;
        lock (gate)
        {
            if (stopped)
                throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            if (sequence == long.MaxValue)
                throw new InvalidOperationException("Subscription sequence exhausted");
            entry = new Entry(handler, priority, sequence++);
            entries.Add(entry);
            PublishLocked();
        }
        onChanged?.Invoke();
        return new Subscription(this, entry);
    }

    void PublishLocked()
    {
        if (entries.Count == 0)
        {
            snapshot = Array.Empty<Entry>();
            return;
        }
        var copy = entries.ToArray();
        Array.Sort(copy, static (a, b) =>
            b.Priority != a.Priority
                ? b.Priority.CompareTo(a.Priority)
                : a.Sequence.CompareTo(b.Sequence));
        snapshot = copy;
    }

    public bool HasSubscribers => snapshot.Length != 0;

    static bool TryEnter(Entry entry)
    {
        if (Volatile.Read(ref entry.Disposed) != 0) return false;
        Interlocked.Increment(ref entry.InFlight);
        if (Volatile.Read(ref entry.Disposed) != 0)
        {
            Interlocked.Decrement(ref entry.InFlight);
            return false;
        }
        return true;
    }

    static void Exit(Entry entry) => Interlocked.Decrement(ref entry.InFlight);

    static void WaitDrained(Entry entry)
    {
        // Only called from threads not dispatching this channel; a handler
        // disposing its own token on the dispatch thread skips the wait.
        while (Volatile.Read(ref entry.InFlight) > 0) Thread.Yield();
    }

    public void Dispatch(T value, Action<Exception> onError) =>
        Dispatch(value, onError, static (handler, error) => handler(error));

    internal void Dispatch<TErrorState>(T value, TErrorState errorState, Action<TErrorState, Exception> reportError)
    {
        if (dispatchDepth != 0)
        {
            reportError(errorState, new InvalidOperationException("Nested dispatch of the same event is not allowed"));
            return;
        }
        dispatchDepth++;
        try
        {
            foreach (var entry in snapshot)
            {
                if (!TryEnter(entry)) continue;
                try { entry.Handler(value); }
                catch (Exception error) { reportError(errorState, error); }
                finally { Exit(entry); }
            }
        }
        finally { dispatchDepth--; }
    }

    /// <summary>
    /// Staged dispatch: each handler runs against a snapshot of the mutable
    /// args state; a throwing handler's partial mutations (including Cancel)
    /// are rolled back before the error is reported, while valid mutations
    /// from earlier handlers stand. When <paramref name="validate"/> is
    /// given, a handler leaving invalid state is rolled back the same way.
    /// </summary>
    public void DispatchStaged<TState>(T value, Func<T, TState> capture,
        Action<T, TState> restore, Action<Exception> onError,
        Func<T, TState, bool>? validate = null)
    {
        if (dispatchDepth != 0)
        {
            onError(new InvalidOperationException("Nested dispatch of the same event is not allowed"));
            return;
        }
        dispatchDepth++;
        try
        {
            foreach (var entry in snapshot)
            {
                if (!TryEnter(entry)) continue;
                try
                {
                    var state = capture(value);
                    try
                    {
                        entry.Handler(value);
                        if (validate is not null && !validate(value, state))
                        {
                            restore(value, state);
                            onError(new ArgumentOutOfRangeException(nameof(value),
                                "Staged mutation left invalid argument state; handler changes were rolled back"));
                        }
                    }
                    catch (Exception error)
                    {
                        restore(value, state);
                        onError(error);
                    }
                }
                finally { Exit(entry); }
            }
        }
        finally { dispatchDepth--; }
    }

    public void Clear()
    {
        Entry[] drained;
        lock (gate)
        {
            stopped = true;
            drained = entries.ToArray();
            foreach (var entry in drained) Interlocked.Exchange(ref entry.Disposed, 1);
            entries.Clear();
            snapshot = Array.Empty<Entry>();
        }
        FinishRemoval(drained, notify: true);
    }

    private void FinishRemoval(ReadOnlySpan<Entry> removed, bool notify)
    {
        if (notify) onChanged?.Invoke();
        if (dispatchDepth == 0)
            foreach (var entry in removed) WaitDrained(entry);
    }

    void Remove(Entry entry)
    {
        bool removed;
        lock (gate)
        {
            Interlocked.Exchange(ref entry.Disposed, 1);
            removed = entries.Remove(entry);
            if (removed) PublishLocked();
        }
        FinishRemoval([entry], notify: removed);
    }

    sealed class Subscription(EventChannel<T> channel, Entry subscribed) : IDisposable
    {
        Entry? entry = subscribed;

        public void Dispose()
        {
            var current = Interlocked.Exchange(ref entry, null);
            if (current is not null) channel.Remove(current);
        }
    }
}

internal sealed class PluginEventSubscriptions : IPluginEvents
{
    private readonly List<IGenerationEventChannel> ownedChannels = [];
    private readonly IGenerationEventChannel?[] notificationChannels = new IGenerationEventChannel?[PluginNotifications.SealAndGetCount()];
    private readonly object notificationGate = new();
    private readonly Action publishInterest;
    private bool notificationsRetired;

    internal EventChannel<Scp914ItemOutcomeEvent> Scp914ItemOutcomeChannel { get; }

    public IDisposable Scp914ItemOutcome(Action<Scp914ItemOutcomeEvent> handler, int priority = 0) =>
        Scp914ItemOutcomeChannel.Subscribe(handler, priority);

    internal EventChannel<FirearmAdsChangedEvent> FirearmAdsChangedChannel { get; }

    public IDisposable FirearmAdsChanged(Action<FirearmAdsChangedEvent> handler, int priority = 0) =>
        FirearmAdsChangedChannel.Subscribe(handler, priority);

    internal EventChannel<Scp049ResurrectionCompletedEvent> Scp049ResurrectionCompletedChannel { get; }

    public IDisposable Scp049ResurrectionCompleted(Action<Scp049ResurrectionCompletedEvent> handler, int priority = 0) =>
        Scp049ResurrectionCompletedChannel.Subscribe(handler, priority);

    internal EventChannel<RoleChangedEvent> RoleChangedChannel { get; }
    private readonly EventChannel<PlayerEvent> playerAdded;
    private readonly EventChannel<PlayerEvent> playerJoined;
    private readonly EventChannel<PlayerEvent> playerLeaving;
    readonly EventChannel<BeforeDamageEvent> damageHandlers;
    readonly EventChannel<BeforeRoleChangeEvent> roleChangeHandlers;
    internal EventChannel<PlayerDiedEvent> PlayerDiedChannel { get; }
    internal EventChannel<PlayerHealedEvent> PlayerHealedChannel { get; }
    internal EventChannel<EffectStateChangedEvent> EffectStateChangedChannel { get; }
    private readonly EventChannel<ConnectionOpeningEvent> connectionOpeningHandlers;
    internal EventChannel<ConnectionEvent> ConnectionOpenedChannel { get; }
    internal EventChannel<ConnectionEvent> ConnectionClosedChannel { get; }
    internal EventChannel<ItemPickedUpEvent> ItemPickedUpChannel { get; }
    internal EventChannel<ItemDroppedEvent> ItemDroppedChannel { get; }
    internal EventChannel<ItemSelectedEvent> ItemSelectedChannel { get; }
    internal EventChannel<ItemRemovedEvent> ItemRemovedChannel { get; }
    public ItemUseSubscriptions ItemUse { get; }
    internal EventChannel<ShotFiredEvent> ShotFiredChannel { get; }
    internal EventChannel<AttachmentChangedEvent> AttachmentChangedChannel { get; }
    public ReloadSubscriptions Reload { get; }
    internal EventChannel<DoorInteractedEvent> DoorInteractedChannel { get; }
    internal EventChannel<ElevatorUsedEvent> ElevatorUsedChannel { get; }
    internal EventChannel<LockerToggledEvent> LockerToggledChannel { get; }
    internal EventChannel<RoundStartedEvent> RoundStartedChannel { get; }
    internal EventChannel<WaitingForPlayersEnteredEvent> WaitingForPlayersEnteredChannel { get; }
    internal EventChannel<RoundEndedEvent> RoundEndedChannel { get; }
    internal EventChannel<WaveSpawnedEvent> WaveSpawnedChannel { get; }
    internal EventChannel<WarheadStartedEvent> WarheadStartedChannel { get; }
    internal EventChannel<WarheadDetonatedEvent> WarheadDetonatedChannel { get; }
    internal EventChannel<AbilityUsedEvent> AbilityUsedChannel { get; }
    internal EventChannel<GeneratorStartedEvent> GeneratorStartedChannel { get; }
    internal EventChannel<GeneratorEngagedEvent> GeneratorEngagedChannel { get; }
    internal EventChannel<TeslaShockedEvent> TeslaShockedChannel { get; }
    internal EventChannel<DecontaminationPhaseChangedEvent> DecontaminationPhaseChangedChannel { get; }
    internal EventChannel<PlayerEscapedEvent> PlayerEscapedChannel { get; }
    internal EventChannel<PlayerTeleportedEvent> PlayerTeleportedChannel { get; }
    internal EventChannel<AdminToyInteractedEvent> AdminToyInteractedChannel { get; }
    internal EventChannel<AudioLogPlaybackStartedEvent> AudioLogPlaybackStartedChannel { get; }
    internal EventChannel<LandlineUsedEvent> LandlineUsedChannel { get; }
    internal EventChannel<PocketDimensionCapturedEvent> PocketDimensionCapturedChannel { get; }
    internal EventChannel<PocketDimensionEscapedEvent> PocketDimensionEscapedChannel { get; }
    internal EventChannel<PocketDimensionFailedEvent> PocketDimensionFailedChannel { get; }
    internal EventChannel<IntercomUsageStartedEvent> IntercomUsageStartedChannel { get; }
    internal EventChannel<IntercomUsageEndedEvent> IntercomUsageEndedChannel { get; }
    internal EventChannel<Scp914ActivatedEvent> Scp914ActivatedChannel { get; }
    internal EventChannel<ThrowableThrownEvent> ThrowableThrownChannel { get; }
    internal EventChannel<WarheadCancelledEvent> WarheadCancelledChannel { get; }
    internal EventChannel<PlayerHandcuffedEvent> PlayerHandcuffedChannel { get; }
    internal EventChannel<PlayerHandcuffsRemovedEvent> PlayerHandcuffsRemovedChannel { get; }
    internal EventChannel<CassieAnnouncementQueuedEvent> CassieAnnouncementQueuedChannel { get; }
    internal EventChannel<SpectatingTargetChangedEvent> SpectatingTargetChangedChannel { get; }
    internal EventChannel<RadioToggledEvent> RadioToggledChannel { get; }
    internal EventChannel<WarheadLeverToggledEvent> WarheadLeverToggledChannel { get; }
    internal EventChannel<GeneratorUnlockedEvent> GeneratorUnlockedChannel { get; }
    internal EventChannel<GeneratorDoorToggledEvent> GeneratorDoorToggledChannel { get; }
    internal EventChannel<GeneratorActivationStoppedEvent> GeneratorActivationStoppedChannel { get; }
    internal EventChannel<VoiceChannelChangedEvent> VoiceChannelChangedChannel { get; }
    internal EventChannel<MuteFlagsChangedEvent> MuteFlagsChangedChannel { get; }
    internal EventChannel<RoundRestartRequestedEvent> RoundRestartRequestedChannel { get; }
    internal EventChannel<RoundRestartedEvent> RoundRestartedChannel { get; }
    internal EventChannel<Scp914KnobChangedEvent> Scp914KnobChangedChannel { get; }
    internal EventChannel<GrenadeExplodedEvent> GrenadeExplodedChannel { get; }
    internal EventChannel<JailbirdAttackedEvent> JailbirdAttackedChannel { get; }
    internal EventChannel<JailbirdExplodedEvent> JailbirdExplodedChannel { get; }
    internal EventChannel<Scp914CycleCompletedEvent> Scp914CycleCompletedChannel { get; }
    internal EventChannel<WarheadPanelUnlockedEvent> WarheadPanelUnlockedChannel { get; }
    internal EventChannel<VoiceStartedTransmittingEvent> VoiceStartedTransmittingChannel { get; }
    internal EventChannel<DryFiredEvent> DryFiredChannel { get; }
    internal EventChannel<MicroHidExplodedEvent> MicroHidExplodedChannel { get; }
    internal EventChannel<MicroHidWindDownEvent> MicroHidWindDownChannel { get; }
    readonly EventChannel<BeforeCustomEffectAppliedEvent> beforeCustomEffectAppliedHandlers;
    internal EventChannel<CustomEffectAppliedEvent> CustomEffectAppliedChannel { get; }
    internal EventChannel<CustomEffectRemovedEvent> CustomEffectRemovedChannel { get; }
    internal EventChannel<CustomEffectTickedEvent> CustomEffectTickedChannel { get; }

    /// <summary>Notified (outside any channel gate) whenever interest-gated subscription state changes.</summary>
    internal Action? DamageInterestChanged;

    public PlayerSubscriptions Player { get; }

    internal PluginEventSubscriptions(Action<Action> defer)
    {
        Player = new(this, defer);
        publishInterest = () => DamageInterestChanged?.Invoke();
        RoleChangedChannel = CreateChannel<RoleChangedEvent>();
        playerAdded = CreateChannel<PlayerEvent>();
        playerJoined = CreateChannel<PlayerEvent>();
        playerLeaving = CreateChannel<PlayerEvent>();
        damageHandlers = CreateChannel<BeforeDamageEvent>(publishInterest);
        roleChangeHandlers = CreateChannel<BeforeRoleChangeEvent>(publishInterest);
        PlayerDiedChannel = CreateChannel<PlayerDiedEvent>(publishInterest);
        PlayerHealedChannel = CreateNotificationChannel(PluginNotifications.PlayerHealed);
        EffectStateChangedChannel = CreateChannel<EffectStateChangedEvent>(publishInterest);
        connectionOpeningHandlers = CreateChannel<ConnectionOpeningEvent>();
        ConnectionOpenedChannel = CreateNotificationChannel(PluginNotifications.ConnectionOpened);
        ConnectionClosedChannel = CreateNotificationChannel(PluginNotifications.ConnectionClosed);
        ItemPickedUpChannel = CreateNotificationChannel(PluginNotifications.ItemPickedUp);
        ItemDroppedChannel = CreateNotificationChannel(PluginNotifications.ItemDropped);
        ItemSelectedChannel = CreateChannel<ItemSelectedEvent>(publishInterest);
        ItemRemovedChannel = CreateChannel<ItemRemovedEvent>(publishInterest);
        ItemUse = new ItemUseSubscriptions(
            CreateChannel<ItemUseStartedEvent>(publishInterest),
            CreateChannel<ItemUseActivatedEvent>(publishInterest),
            CreateChannel<ItemUseCompletedEvent>(publishInterest),
            CreateChannel<ItemUseCancelledEvent>(publishInterest));
        ShotFiredChannel = CreateNotificationChannel(PluginNotifications.ShotFired);
        AttachmentChangedChannel = CreateChannel<AttachmentChangedEvent>(publishInterest);
        Reload = new ReloadSubscriptions(
            CreateChannel<ReloadStartedEvent>(publishInterest),
            CreateChannel<ReloadCompletedEvent>(publishInterest),
            CreateChannel<ReloadCancelledEvent>(publishInterest));
        DoorInteractedChannel = CreateChannel<DoorInteractedEvent>(publishInterest);
        ElevatorUsedChannel = CreateChannel<ElevatorUsedEvent>(publishInterest);
        LockerToggledChannel = CreateChannel<LockerToggledEvent>(publishInterest);
        RoundStartedChannel = CreateChannel<RoundStartedEvent>(publishInterest);
        WaitingForPlayersEnteredChannel = CreateChannel<WaitingForPlayersEnteredEvent>();
        RoundEndedChannel = CreateChannel<RoundEndedEvent>(publishInterest);
        WaveSpawnedChannel = CreateChannel<WaveSpawnedEvent>(publishInterest);
        WarheadStartedChannel = CreateChannel<WarheadStartedEvent>(publishInterest);
        WarheadDetonatedChannel = CreateChannel<WarheadDetonatedEvent>(publishInterest);
        AbilityUsedChannel = CreateChannel<AbilityUsedEvent>(publishInterest);
        GeneratorStartedChannel = CreateChannel<GeneratorStartedEvent>(publishInterest);
        GeneratorEngagedChannel = CreateChannel<GeneratorEngagedEvent>(publishInterest);
        TeslaShockedChannel = CreateChannel<TeslaShockedEvent>(publishInterest);
        DecontaminationPhaseChangedChannel = CreateChannel<DecontaminationPhaseChangedEvent>(publishInterest);
        PlayerEscapedChannel = CreateChannel<PlayerEscapedEvent>(publishInterest);
        PlayerTeleportedChannel = CreateChannel<PlayerTeleportedEvent>(publishInterest);
        AdminToyInteractedChannel = CreateChannel<AdminToyInteractedEvent>(publishInterest);
        AudioLogPlaybackStartedChannel = CreateChannel<AudioLogPlaybackStartedEvent>();
        LandlineUsedChannel = CreateChannel<LandlineUsedEvent>(publishInterest);
        PocketDimensionCapturedChannel = CreateChannel<PocketDimensionCapturedEvent>(publishInterest);
        PocketDimensionEscapedChannel = CreateChannel<PocketDimensionEscapedEvent>(publishInterest);
        PocketDimensionFailedChannel = CreateChannel<PocketDimensionFailedEvent>(publishInterest);
        IntercomUsageStartedChannel = CreateChannel<IntercomUsageStartedEvent>(publishInterest);
        IntercomUsageEndedChannel = CreateChannel<IntercomUsageEndedEvent>(publishInterest);
        Scp914ActivatedChannel = CreateChannel<Scp914ActivatedEvent>(publishInterest);
        ThrowableThrownChannel = CreateChannel<ThrowableThrownEvent>(publishInterest);
        WarheadCancelledChannel = CreateChannel<WarheadCancelledEvent>(publishInterest);
        PlayerHandcuffedChannel = CreateChannel<PlayerHandcuffedEvent>(publishInterest);
        PlayerHandcuffsRemovedChannel = CreateChannel<PlayerHandcuffsRemovedEvent>(publishInterest);
        CassieAnnouncementQueuedChannel = CreateChannel<CassieAnnouncementQueuedEvent>(publishInterest);
        SpectatingTargetChangedChannel = CreateChannel<SpectatingTargetChangedEvent>(publishInterest);
        RadioToggledChannel = CreateChannel<RadioToggledEvent>(publishInterest);
        WarheadLeverToggledChannel = CreateChannel<WarheadLeverToggledEvent>(publishInterest);
        GeneratorUnlockedChannel = CreateChannel<GeneratorUnlockedEvent>(publishInterest);
        GeneratorDoorToggledChannel = CreateChannel<GeneratorDoorToggledEvent>(publishInterest);
        GeneratorActivationStoppedChannel = CreateChannel<GeneratorActivationStoppedEvent>(publishInterest);
        VoiceChannelChangedChannel = CreateChannel<VoiceChannelChangedEvent>(publishInterest);
        MuteFlagsChangedChannel = CreateChannel<MuteFlagsChangedEvent>(publishInterest);
        RoundRestartRequestedChannel = CreateChannel<RoundRestartRequestedEvent>(publishInterest);
        RoundRestartedChannel = CreateChannel<RoundRestartedEvent>(publishInterest);
        Scp914KnobChangedChannel = CreateChannel<Scp914KnobChangedEvent>(publishInterest);
        GrenadeExplodedChannel = CreateChannel<GrenadeExplodedEvent>(publishInterest);
        JailbirdAttackedChannel = CreateChannel<JailbirdAttackedEvent>(publishInterest);
        JailbirdExplodedChannel = CreateChannel<JailbirdExplodedEvent>(publishInterest);
        Scp914CycleCompletedChannel = CreateChannel<Scp914CycleCompletedEvent>(publishInterest);
        WarheadPanelUnlockedChannel = CreateChannel<WarheadPanelUnlockedEvent>(publishInterest);
        VoiceStartedTransmittingChannel = CreateChannel<VoiceStartedTransmittingEvent>(publishInterest);
        DryFiredChannel = CreateChannel<DryFiredEvent>(publishInterest);
        MicroHidExplodedChannel = CreateChannel<MicroHidExplodedEvent>(publishInterest);
        MicroHidWindDownChannel = CreateChannel<MicroHidWindDownEvent>(publishInterest);
        beforeCustomEffectAppliedHandlers = CreateChannel<BeforeCustomEffectAppliedEvent>(publishInterest);
        CustomEffectAppliedChannel = CreateChannel<CustomEffectAppliedEvent>(publishInterest);
        CustomEffectRemovedChannel = CreateChannel<CustomEffectRemovedEvent>(publishInterest);
        CustomEffectTickedChannel = CreateChannel<CustomEffectTickedEvent>(publishInterest);
        Scp914ItemOutcomeChannel = CreateChannel<Scp914ItemOutcomeEvent>();
        FirearmAdsChangedChannel = CreateNotificationChannel(PluginNotifications.FirearmAdsChanged);
        Scp049ResurrectionCompletedChannel = CreateChannel<Scp049ResurrectionCompletedEvent>();
    }

    public IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0) =>
        RoleChangedChannel.Subscribe(handler, priority);

    public IDisposable PlayerAdded(Action<PlayerEvent> handler, int priority = 0) =>
        playerAdded.Subscribe(handler, priority);

    public IDisposable PlayerJoined(Action<PlayerEvent> handler, int priority = 0) =>
        playerJoined.Subscribe(handler, priority);

    public IDisposable PlayerLeaving(Action<PlayerEvent> handler, int priority = 0) =>
        playerLeaving.Subscribe(handler, priority);

    public IDisposable BeforeDamage(Action<BeforeDamageEvent> handler, int priority = 0) =>
        damageHandlers.Subscribe(handler, priority);

    public IDisposable BeforeRoleChange(Action<BeforeRoleChangeEvent> handler, int priority = 0) =>
        roleChangeHandlers.Subscribe(handler, priority);

    public IDisposable PlayerDied(Action<PlayerDiedEvent> handler, int priority = 0) =>
        PlayerDiedChannel.Subscribe(handler, priority);

    public IDisposable PlayerHealed(Action<PlayerHealedEvent> handler, int priority = 0) =>
        PlayerHealedChannel.Subscribe(handler, priority);

    public IDisposable EffectStateChanged(Action<EffectStateChangedEvent> handler, int priority = 0) =>
        EffectStateChangedChannel.Subscribe(handler, priority);

    public IDisposable ConnectionOpening(Action<ConnectionOpeningEvent> handler, int priority = 0) =>
        connectionOpeningHandlers.Subscribe(handler, priority);

    public IDisposable ConnectionOpened(Action<ConnectionEvent> handler, int priority = 0) =>
        ConnectionOpenedChannel.Subscribe(handler, priority);

    public IDisposable ConnectionClosed(Action<ConnectionEvent> handler, int priority = 0) =>
        ConnectionClosedChannel.Subscribe(handler, priority);

    public IDisposable ItemPickedUp(Action<ItemPickedUpEvent> handler, int priority = 0) =>
        ItemPickedUpChannel.Subscribe(handler, priority);

    public IDisposable ItemDropped(Action<ItemDroppedEvent> handler, int priority = 0) =>
        ItemDroppedChannel.Subscribe(handler, priority);

    public IDisposable ItemSelected(Action<ItemSelectedEvent> handler, int priority = 0) =>
        ItemSelectedChannel.Subscribe(handler, priority);

    public IDisposable ItemRemoved(Action<ItemRemovedEvent> handler, int priority = 0) =>
        ItemRemovedChannel.Subscribe(handler, priority);

    public IDisposable ShotFired(Action<ShotFiredEvent> handler, int priority = 0) =>
        ShotFiredChannel.Subscribe(handler, priority);

    public IDisposable AttachmentChanged(Action<AttachmentChangedEvent> handler, int priority = 0) =>
        AttachmentChangedChannel.Subscribe(handler, priority);

    public IDisposable DoorInteracted(Action<DoorInteractedEvent> handler, int priority = 0) =>
        DoorInteractedChannel.Subscribe(handler, priority);

    public IDisposable ElevatorUsed(Action<ElevatorUsedEvent> handler, int priority = 0) =>
        ElevatorUsedChannel.Subscribe(handler, priority);

    public IDisposable LockerToggled(Action<LockerToggledEvent> handler, int priority = 0) =>
        LockerToggledChannel.Subscribe(handler, priority);

    public IDisposable RoundStarted(Action<RoundStartedEvent> handler, int priority = 0) =>
        RoundStartedChannel.Subscribe(handler, priority);

    public IDisposable WaitingForPlayersEntered(Action<WaitingForPlayersEnteredEvent> handler, int priority = 0) =>
        WaitingForPlayersEnteredChannel.Subscribe(handler, priority);

    public IDisposable RoundEnded(Action<RoundEndedEvent> handler, int priority = 0) =>
        RoundEndedChannel.Subscribe(handler, priority);

    public IDisposable WaveSpawned(Action<WaveSpawnedEvent> handler, int priority = 0) =>
        WaveSpawnedChannel.Subscribe(handler, priority);

    public IDisposable WarheadStarted(Action<WarheadStartedEvent> handler, int priority = 0) =>
        WarheadStartedChannel.Subscribe(handler, priority);

    public IDisposable WarheadDetonated(Action<WarheadDetonatedEvent> handler, int priority = 0) =>
        WarheadDetonatedChannel.Subscribe(handler, priority);

    public IDisposable AbilityUsed(Action<AbilityUsedEvent> handler, int priority = 0) =>
        AbilityUsedChannel.Subscribe(handler, priority);

    public IDisposable GeneratorStarted(Action<GeneratorStartedEvent> handler, int priority = 0) =>
        GeneratorStartedChannel.Subscribe(handler, priority);

    public IDisposable GeneratorEngaged(Action<GeneratorEngagedEvent> handler, int priority = 0) =>
        GeneratorEngagedChannel.Subscribe(handler, priority);

    public IDisposable TeslaShocked(Action<TeslaShockedEvent> handler, int priority = 0) =>
        TeslaShockedChannel.Subscribe(handler, priority);

    public IDisposable DecontaminationPhaseChanged(Action<DecontaminationPhaseChangedEvent> handler, int priority = 0) =>
        DecontaminationPhaseChangedChannel.Subscribe(handler, priority);

    public IDisposable PlayerEscaped(Action<PlayerEscapedEvent> handler, int priority = 0) =>
        PlayerEscapedChannel.Subscribe(handler, priority);

    public IDisposable PlayerTeleported(Action<PlayerTeleportedEvent> handler, int priority = 0) =>
        PlayerTeleportedChannel.Subscribe(handler, priority);

    public IDisposable AdminToyInteracted(Action<AdminToyInteractedEvent> handler, int priority = 0) =>
        AdminToyInteractedChannel.Subscribe(handler, priority);

    public IDisposable AudioLogPlaybackStarted(Action<AudioLogPlaybackStartedEvent> handler, int priority = 0) =>
        AudioLogPlaybackStartedChannel.Subscribe(handler, priority);

    public IDisposable LandlineUsed(Action<LandlineUsedEvent> handler, int priority = 0) =>
        LandlineUsedChannel.Subscribe(handler, priority);

    public IDisposable PocketDimensionCaptured(Action<PocketDimensionCapturedEvent> handler, int priority = 0) =>
        PocketDimensionCapturedChannel.Subscribe(handler, priority);

    public IDisposable PocketDimensionEscaped(Action<PocketDimensionEscapedEvent> handler, int priority = 0) =>
        PocketDimensionEscapedChannel.Subscribe(handler, priority);

    public IDisposable PocketDimensionFailed(Action<PocketDimensionFailedEvent> handler, int priority = 0) =>
        PocketDimensionFailedChannel.Subscribe(handler, priority);

    public IDisposable IntercomUsageStarted(Action<IntercomUsageStartedEvent> handler, int priority = 0) =>
        IntercomUsageStartedChannel.Subscribe(handler, priority);

    public IDisposable IntercomUsageEnded(Action<IntercomUsageEndedEvent> handler, int priority = 0) =>
        IntercomUsageEndedChannel.Subscribe(handler, priority);

    public IDisposable Scp914Activated(Action<Scp914ActivatedEvent> handler, int priority = 0) =>
        Scp914ActivatedChannel.Subscribe(handler, priority);

    public IDisposable ThrowableThrown(Action<ThrowableThrownEvent> handler, int priority = 0) =>
        ThrowableThrownChannel.Subscribe(handler, priority);

    public IDisposable WarheadCancelled(Action<WarheadCancelledEvent> handler, int priority = 0) =>
        WarheadCancelledChannel.Subscribe(handler, priority);

    public IDisposable PlayerHandcuffed(Action<PlayerHandcuffedEvent> handler, int priority = 0) =>
        PlayerHandcuffedChannel.Subscribe(handler, priority);

    public IDisposable PlayerHandcuffsRemoved(Action<PlayerHandcuffsRemovedEvent> handler, int priority = 0) =>
        PlayerHandcuffsRemovedChannel.Subscribe(handler, priority);

    public IDisposable CassieAnnouncementQueued(Action<CassieAnnouncementQueuedEvent> handler, int priority = 0) =>
        CassieAnnouncementQueuedChannel.Subscribe(handler, priority);

    public IDisposable SpectatingTargetChanged(Action<SpectatingTargetChangedEvent> handler, int priority = 0) =>
        SpectatingTargetChangedChannel.Subscribe(handler, priority);

    public IDisposable RadioToggled(Action<RadioToggledEvent> handler, int priority = 0) =>
        RadioToggledChannel.Subscribe(handler, priority);

    public IDisposable WarheadLeverToggled(Action<WarheadLeverToggledEvent> handler, int priority = 0) =>
        WarheadLeverToggledChannel.Subscribe(handler, priority);

    public IDisposable GeneratorUnlocked(Action<GeneratorUnlockedEvent> handler, int priority = 0) =>
        GeneratorUnlockedChannel.Subscribe(handler, priority);

    public IDisposable GeneratorDoorToggled(Action<GeneratorDoorToggledEvent> handler, int priority = 0) =>
        GeneratorDoorToggledChannel.Subscribe(handler, priority);

    public IDisposable GeneratorActivationStopped(Action<GeneratorActivationStoppedEvent> handler, int priority = 0) =>
        GeneratorActivationStoppedChannel.Subscribe(handler, priority);

    public IDisposable VoiceChannelChanged(Action<VoiceChannelChangedEvent> handler, int priority = 0) =>
        VoiceChannelChangedChannel.Subscribe(handler, priority);

    public IDisposable MuteFlagsChanged(Action<MuteFlagsChangedEvent> handler, int priority = 0) =>
        MuteFlagsChangedChannel.Subscribe(handler, priority);

    public IDisposable RoundRestartRequested(Action<RoundRestartRequestedEvent> handler, int priority = 0) =>
        RoundRestartRequestedChannel.Subscribe(handler, priority);

    public IDisposable RoundRestarted(Action<RoundRestartedEvent> handler, int priority = 0) =>
        RoundRestartedChannel.Subscribe(handler, priority);

    public IDisposable Scp914KnobChanged(Action<Scp914KnobChangedEvent> handler, int priority = 0) =>
        Scp914KnobChangedChannel.Subscribe(handler, priority);

    public IDisposable GrenadeExploded(Action<GrenadeExplodedEvent> handler, int priority = 0) =>
        GrenadeExplodedChannel.Subscribe(handler, priority);

    public IDisposable JailbirdAttacked(Action<JailbirdAttackedEvent> handler, int priority = 0) =>
        JailbirdAttackedChannel.Subscribe(handler, priority);

    public IDisposable JailbirdExploded(Action<JailbirdExplodedEvent> handler, int priority = 0) =>
        JailbirdExplodedChannel.Subscribe(handler, priority);

    public IDisposable Scp914CycleCompleted(Action<Scp914CycleCompletedEvent> handler, int priority = 0) =>
        Scp914CycleCompletedChannel.Subscribe(handler, priority);

    public IDisposable WarheadPanelUnlocked(Action<WarheadPanelUnlockedEvent> handler, int priority = 0) =>
        WarheadPanelUnlockedChannel.Subscribe(handler, priority);

    public IDisposable VoiceStartedTransmitting(Action<VoiceStartedTransmittingEvent> handler, int priority = 0) =>
        VoiceStartedTransmittingChannel.Subscribe(handler, priority);

    public IDisposable DryFired(Action<DryFiredEvent> handler, int priority = 0) =>
        DryFiredChannel.Subscribe(handler, priority);

    public IDisposable MicroHidExploded(Action<MicroHidExplodedEvent> handler, int priority = 0) =>
        MicroHidExplodedChannel.Subscribe(handler, priority);

    public IDisposable MicroHidWindDown(Action<MicroHidWindDownEvent> handler, int priority = 0) =>
        MicroHidWindDownChannel.Subscribe(handler, priority);

    public IDisposable BeforeCustomEffectApplied(Action<BeforeCustomEffectAppliedEvent> handler, int priority = 0) =>
        beforeCustomEffectAppliedHandlers.Subscribe(handler, priority);

    public IDisposable CustomEffectApplied(Action<CustomEffectAppliedEvent> handler, int priority = 0) =>
        CustomEffectAppliedChannel.Subscribe(handler, priority);

    public IDisposable CustomEffectRemoved(Action<CustomEffectRemovedEvent> handler, int priority = 0) =>
        CustomEffectRemovedChannel.Subscribe(handler, priority);

    public IDisposable CustomEffectTicked(Action<CustomEffectTickedEvent> handler, int priority = 0) =>
        CustomEffectTickedChannel.Subscribe(handler, priority);

    internal bool HasDamageSubscribers => damageHandlers.HasSubscribers;
    internal bool HasBeforeRoleSubscribers => roleChangeHandlers.HasSubscribers;
    internal bool HasConnectionOpeningSubscribers => connectionOpeningHandlers.HasSubscribers;
    internal bool HasWarheadSubscribers =>
        WarheadStartedChannel.HasSubscribers || WarheadDetonatedChannel.HasSubscribers;
    internal bool HasBeforeCustomEffectAppliedSubscribers => beforeCustomEffectAppliedHandlers.HasSubscribers;
    internal bool HasPlayerSubscribers(int kind) => kind switch
    {
        1 => playerAdded.HasSubscribers,
        2 => playerJoined.HasSubscribers,
        3 => playerLeaving.HasSubscribers,
        _ => false,
    };

    internal void DispatchPlayer(int kind, PlayerEvent value, Action<Exception> onError)
    {
        switch (kind)
        {
            case 1: playerAdded.Dispatch(value, onError); break;
            case 2: playerJoined.Dispatch(value, onError); break;
            case 3: playerLeaving.Dispatch(value, onError); break;
        }
    }

    internal void DispatchDamage(BeforeDamageEvent value, Action<Exception> onError) =>
        damageHandlers.DispatchStaged(value,
            static args => (args.Damage, args.IsCancelled),
            static (args, state) => args.RestoreState(state.Damage, state.IsCancelled),
            onError,
            static (args, state) => args.Damage.Equals(state.Damage)
                || double.IsFinite(args.Damage) && args.Damage is >= 0 and <= BeforeDamageEvent.MaxDamage);

    internal void DispatchBeforeRoleChange(BeforeRoleChangeEvent value, Action<Exception> onError) =>
        roleChangeHandlers.DispatchStaged(value,
            static args => (args.NewRole, args.SpawnFlags, args.IsCancelled),
            static (args, state) => args.RestoreState(state.NewRole, state.SpawnFlags, state.IsCancelled),
            onError,
            static (args, _) => (int)args.NewRole is >= -128 and <= 127
                && ((int)args.SpawnFlags == -1 || (int)args.SpawnFlags is >= 0 and <= 255));

    internal void DispatchConnectionOpening(ConnectionOpeningEvent value, Action<Exception> onError) =>
        connectionOpeningHandlers.DispatchStaged(value,
            static args => args.IsCancelled,
            static (args, state) => args.RestoreState(state),
            onError);

    internal void DispatchBeforeCustomEffectApplied(BeforeCustomEffectAppliedEvent value, Action<Exception> onError) =>
        beforeCustomEffectAppliedHandlers.DispatchStaged(value,
            static args => (args.Intensity, args.DurationSeconds, args.HealPerSecond, args.IsCancelled),
            static (args, state) => args.RestoreState(state.Intensity, state.DurationSeconds, state.HealPerSecond, state.IsCancelled),
            onError,
            static (args, _) => float.IsFinite(args.Intensity) && args.Intensity is >= 0 and <= BeforeCustomEffectAppliedEvent.MaxIntensity
                && float.IsFinite(args.DurationSeconds) && args.DurationSeconds is > 0 and <= BeforeCustomEffectAppliedEvent.MaxDurationSeconds
                && float.IsFinite(args.HealPerSecond) && args.HealPerSecond is >= 0 and <= BeforeCustomEffectAppliedEvent.MaxHealPerSecond);

    public IDisposable Subscribe<T>(PluginNotification<T> notification, Action<T> handler, int priority = 0)
    {
        ArgumentNullException.ThrowIfNull(notification);
        ArgumentNullException.ThrowIfNull(handler);

        EventChannel<T> channel;
        lock (notificationGate)
        {
            if (notificationsRetired)
                throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            channel = FindNotificationChannel(notification) ?? CreateNotificationChannel(notification);
        }

        return channel.Subscribe(handler, priority);
    }

    internal EventChannel<T>? FindNotificationChannel<T>(PluginNotification<T> notification) =>
        (EventChannel<T>?)Volatile.Read(ref notificationChannels[notification.Slot]);

    private EventChannel<T> CreateNotificationChannel<T>(PluginNotification<T> notification)
    {
        var channel = CreateChannel<T>(notification.PublishesInterest ? publishInterest : null);
        Volatile.Write(ref notificationChannels[notification.Slot], channel);
        return channel;
    }

    private EventChannel<T> CreateChannel<T>(Action? onChanged = null)
    {
        var channel = new EventChannel<T>(onChanged);
        ownedChannels.Add(channel);
        return channel;
    }

    internal void Clear()
    {
        lock (notificationGate) notificationsRetired = true;

        // Interest observers see each cleared snapshot before the next channel retires.
        foreach (var channel in ownedChannels)
            channel.Clear();
    }
}
