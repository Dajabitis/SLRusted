namespace SLForge.SDK.Events;

/// <summary>Typed event subscriptions owned by one plugin instance/generation.</summary>
public interface IPluginEvents
{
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

    /// <summary>Subscribes when a usable item's use starts. Informational only.</summary>
    IDisposable ItemUseStarted(Action<ItemUseStartedEvent> handler, int priority = 0);

    /// <summary>Subscribes when a usable item activates. Informational only.</summary>
    IDisposable ItemUseActivated(Action<ItemUseActivatedEvent> handler, int priority = 0);

    /// <summary>Subscribes when a usable item's use completes. Informational only.</summary>
    IDisposable ItemUseCompleted(Action<ItemUseCompletedEvent> handler, int priority = 0);

    /// <summary>Subscribes when a usable item's use is cancelled. Informational only.</summary>
    IDisposable ItemUseCancelled(Action<ItemUseCancelledEvent> handler, int priority = 0);

    /// <summary>Subscribes after a firearm shot commits. Informational only.</summary>
    IDisposable ShotFired(Action<ShotFiredEvent> handler, int priority = 0);

    /// <summary>Subscribes after a firearm's attachment code changes. Informational only.</summary>
    IDisposable AttachmentChanged(Action<AttachmentChangedEvent> handler, int priority = 0);

    /// <summary>Subscribes when a firearm reload/unload starts. Informational only.</summary>
    IDisposable ReloadStarted(Action<ReloadStartedEvent> handler, int priority = 0);

    /// <summary>Subscribes when a firearm reload/unload completes. Informational only.</summary>
    IDisposable ReloadCompleted(Action<ReloadCompletedEvent> handler, int priority = 0);

    /// <summary>Subscribes when a firearm reload/unload is cancelled. Informational only.</summary>
    IDisposable ReloadCancelled(Action<ReloadCancelledEvent> handler, int priority = 0);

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
internal sealed class EventChannel<T>(Action? onChanged = null)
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

    public void Dispatch(T value, Action<Exception> onError)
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
                try { entry.Handler(value); }
                catch (Exception error) { onError(error); }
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
        onChanged?.Invoke();
        if (dispatchDepth == 0)
            foreach (var entry in drained) WaitDrained(entry);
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
        if (removed) onChanged?.Invoke();
        if (dispatchDepth == 0) WaitDrained(entry);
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
    readonly EventChannel<Scp914ItemOutcomeEvent> scp914Outcome = new();

    public IDisposable Scp914ItemOutcome(Action<Scp914ItemOutcomeEvent> handler, int priority = 0) =>
        scp914Outcome.Subscribe(handler, priority);

    internal bool HasScp914OutcomeSubscribers => scp914Outcome.HasSubscribers;

    internal void DispatchScp914Outcome(Scp914ItemOutcomeEvent value, Action<Exception> onError) =>
        scp914Outcome.Dispatch(value, onError);

    readonly EventChannel<FirearmAdsChangedEvent> firearmAds = new();

    public IDisposable FirearmAdsChanged(Action<FirearmAdsChangedEvent> handler, int priority = 0) =>
        firearmAds.Subscribe(handler, priority);

    internal bool HasFirearmAdsSubscribers => firearmAds.HasSubscribers;

    internal void DispatchFirearmAdsChanged(FirearmAdsChangedEvent value, Action<Exception> onError) =>
        firearmAds.Dispatch(value, onError);

    readonly EventChannel<Scp049ResurrectionCompletedEvent> scp049Resurrection = new();

    public IDisposable Scp049ResurrectionCompleted(Action<Scp049ResurrectionCompletedEvent> handler, int priority = 0) =>
        scp049Resurrection.Subscribe(handler, priority);

    internal bool HasScp049ResurrectionSubscribers => scp049Resurrection.HasSubscribers;

    internal void DispatchScp049Resurrection(Scp049ResurrectionCompletedEvent value, Action<Exception> onError) =>
        scp049Resurrection.Dispatch(value, onError);
    readonly EventChannel<RoleChangedEvent> roleChanged = new();
    readonly EventChannel<PlayerEvent> playerAdded = new();
    readonly EventChannel<PlayerEvent> playerJoined = new();
    readonly EventChannel<PlayerEvent> playerLeaving = new();
    readonly EventChannel<BeforeDamageEvent> damageHandlers;
    readonly EventChannel<BeforeRoleChangeEvent> roleChangeHandlers;
    readonly EventChannel<PlayerDiedEvent> diedHandlers;
    readonly EventChannel<PlayerHealedEvent> healedHandlers;
    readonly EventChannel<EffectStateChangedEvent> effectHandlers;
    readonly EventChannel<ConnectionOpeningEvent> connectionOpeningHandlers = new();
    readonly EventChannel<ConnectionEvent> connectionOpenedHandlers = new();
    readonly EventChannel<ConnectionEvent> connectionClosedHandlers = new();
    readonly EventChannel<ItemPickedUpEvent> itemPickedUpHandlers;
    readonly EventChannel<ItemDroppedEvent> itemDroppedHandlers;
    readonly EventChannel<ItemSelectedEvent> itemSelectedHandlers;
    readonly EventChannel<ItemRemovedEvent> itemRemovedHandlers;
    readonly EventChannel<ItemUseStartedEvent> itemUseStartedHandlers;
    readonly EventChannel<ItemUseActivatedEvent> itemUseActivatedHandlers;
    readonly EventChannel<ItemUseCompletedEvent> itemUseCompletedHandlers;
    readonly EventChannel<ItemUseCancelledEvent> itemUseCancelledHandlers;
    readonly EventChannel<ShotFiredEvent> shotFiredHandlers;
    readonly EventChannel<AttachmentChangedEvent> attachmentChangedHandlers;
    readonly EventChannel<ReloadStartedEvent> reloadStartedHandlers;
    readonly EventChannel<ReloadCompletedEvent> reloadCompletedHandlers;
    readonly EventChannel<ReloadCancelledEvent> reloadCancelledHandlers;
    readonly EventChannel<DoorInteractedEvent> doorInteractedHandlers;
    readonly EventChannel<ElevatorUsedEvent> elevatorUsedHandlers;
    readonly EventChannel<LockerToggledEvent> lockerToggledHandlers;
    readonly EventChannel<RoundStartedEvent> roundStartedHandlers;
    readonly EventChannel<WaitingForPlayersEnteredEvent> lobbyEntryHandlers = new();
    readonly EventChannel<RoundEndedEvent> roundEndedHandlers;
    readonly EventChannel<WaveSpawnedEvent> waveSpawnedHandlers;
    readonly EventChannel<WarheadStartedEvent> warheadStartedHandlers;
    readonly EventChannel<WarheadDetonatedEvent> warheadDetonatedHandlers;
    readonly EventChannel<AbilityUsedEvent> abilityUsedHandlers;
    readonly EventChannel<GeneratorStartedEvent> generatorStartedHandlers;
    readonly EventChannel<GeneratorEngagedEvent> generatorEngagedHandlers;
    readonly EventChannel<TeslaShockedEvent> teslaShockedHandlers;
    readonly EventChannel<DecontaminationPhaseChangedEvent> decontaminationPhaseChangedHandlers;
    readonly EventChannel<PlayerEscapedEvent> playerEscapedHandlers;
    readonly EventChannel<PlayerTeleportedEvent> playerTeleportedHandlers;
    readonly EventChannel<AdminToyInteractedEvent> adminToyInteractedHandlers;
    readonly EventChannel<AudioLogPlaybackStartedEvent> audioLogPlaybackHandlers = new();
    readonly EventChannel<LandlineUsedEvent> landlineUsedHandlers;
    readonly EventChannel<PocketDimensionCapturedEvent> pocketDimensionCapturedHandlers;
    readonly EventChannel<PocketDimensionEscapedEvent> pocketDimensionEscapedHandlers;
    readonly EventChannel<PocketDimensionFailedEvent> pocketDimensionFailedHandlers;
    readonly EventChannel<IntercomUsageStartedEvent> intercomUsageStartedHandlers;
    readonly EventChannel<IntercomUsageEndedEvent> intercomUsageEndedHandlers;
    readonly EventChannel<Scp914ActivatedEvent> scp914ActivatedHandlers;
    readonly EventChannel<ThrowableThrownEvent> throwableThrownHandlers;
    readonly EventChannel<WarheadCancelledEvent> warheadCancelledHandlers;
    readonly EventChannel<PlayerHandcuffedEvent> playerHandcuffedHandlers;
    readonly EventChannel<PlayerHandcuffsRemovedEvent> playerHandcuffsRemovedHandlers;
    readonly EventChannel<CassieAnnouncementQueuedEvent> cassieAnnouncementQueuedHandlers;
    readonly EventChannel<SpectatingTargetChangedEvent> spectatingTargetChangedHandlers;
    readonly EventChannel<RadioToggledEvent> radioToggledHandlers;
    readonly EventChannel<WarheadLeverToggledEvent> warheadLeverToggledHandlers;
    readonly EventChannel<GeneratorUnlockedEvent> generatorUnlockedHandlers;
    readonly EventChannel<GeneratorDoorToggledEvent> generatorDoorToggledHandlers;
    readonly EventChannel<GeneratorActivationStoppedEvent> generatorActivationStoppedHandlers;
    readonly EventChannel<VoiceChannelChangedEvent> voiceChannelChangedHandlers;
    readonly EventChannel<MuteFlagsChangedEvent> muteFlagsChangedHandlers;
    readonly EventChannel<RoundRestartRequestedEvent> roundRestartRequestedHandlers;
    readonly EventChannel<RoundRestartedEvent> roundRestartedHandlers;
    readonly EventChannel<Scp914KnobChangedEvent> scp914KnobChangedHandlers;
    readonly EventChannel<GrenadeExplodedEvent> grenadeExplodedHandlers;
    readonly EventChannel<JailbirdAttackedEvent> jailbirdAttackedHandlers;
    readonly EventChannel<JailbirdExplodedEvent> jailbirdExplodedHandlers;
    readonly EventChannel<Scp914CycleCompletedEvent> scp914CycleCompletedHandlers;
    readonly EventChannel<WarheadPanelUnlockedEvent> warheadPanelUnlockedHandlers;
    readonly EventChannel<VoiceStartedTransmittingEvent> voiceStartedTransmittingHandlers;
    readonly EventChannel<DryFiredEvent> dryFiredHandlers;
    readonly EventChannel<MicroHidExplodedEvent> microHidExplodedHandlers;
    readonly EventChannel<MicroHidWindDownEvent> microHidWindDownHandlers;
    readonly EventChannel<BeforeCustomEffectAppliedEvent> beforeCustomEffectAppliedHandlers;
    readonly EventChannel<CustomEffectAppliedEvent> customEffectAppliedHandlers;
    readonly EventChannel<CustomEffectRemovedEvent> customEffectRemovedHandlers;
    readonly EventChannel<CustomEffectTickedEvent> customEffectTickedHandlers;

    /// <summary>Notified (outside any channel gate) whenever interest-gated subscription state changes.</summary>
    internal Action? DamageInterestChanged;

    public PlayerSubscriptions Player { get; }

    internal PluginEventSubscriptions(Action<Action> defer)
    {
        Player = new(this, defer);
        damageHandlers = new EventChannel<BeforeDamageEvent>(() => DamageInterestChanged?.Invoke());
        roleChangeHandlers = new EventChannel<BeforeRoleChangeEvent>(() => DamageInterestChanged?.Invoke());
        diedHandlers = new EventChannel<PlayerDiedEvent>(() => DamageInterestChanged?.Invoke());
        healedHandlers = new EventChannel<PlayerHealedEvent>(() => DamageInterestChanged?.Invoke());
        effectHandlers = new EventChannel<EffectStateChangedEvent>(() => DamageInterestChanged?.Invoke());
        itemPickedUpHandlers = new EventChannel<ItemPickedUpEvent>(() => DamageInterestChanged?.Invoke());
        itemDroppedHandlers = new EventChannel<ItemDroppedEvent>(() => DamageInterestChanged?.Invoke());
        itemSelectedHandlers = new EventChannel<ItemSelectedEvent>(() => DamageInterestChanged?.Invoke());
        itemRemovedHandlers = new EventChannel<ItemRemovedEvent>(() => DamageInterestChanged?.Invoke());
        itemUseStartedHandlers = new EventChannel<ItemUseStartedEvent>(() => DamageInterestChanged?.Invoke());
        itemUseActivatedHandlers = new EventChannel<ItemUseActivatedEvent>(() => DamageInterestChanged?.Invoke());
        itemUseCompletedHandlers = new EventChannel<ItemUseCompletedEvent>(() => DamageInterestChanged?.Invoke());
        itemUseCancelledHandlers = new EventChannel<ItemUseCancelledEvent>(() => DamageInterestChanged?.Invoke());
        shotFiredHandlers = new EventChannel<ShotFiredEvent>(() => DamageInterestChanged?.Invoke());
        attachmentChangedHandlers = new EventChannel<AttachmentChangedEvent>(() => DamageInterestChanged?.Invoke());
        reloadStartedHandlers = new EventChannel<ReloadStartedEvent>(() => DamageInterestChanged?.Invoke());
        reloadCompletedHandlers = new EventChannel<ReloadCompletedEvent>(() => DamageInterestChanged?.Invoke());
        reloadCancelledHandlers = new EventChannel<ReloadCancelledEvent>(() => DamageInterestChanged?.Invoke());
        doorInteractedHandlers = new EventChannel<DoorInteractedEvent>(() => DamageInterestChanged?.Invoke());
        elevatorUsedHandlers = new EventChannel<ElevatorUsedEvent>(() => DamageInterestChanged?.Invoke());
        lockerToggledHandlers = new EventChannel<LockerToggledEvent>(() => DamageInterestChanged?.Invoke());
        roundStartedHandlers = new EventChannel<RoundStartedEvent>(() => DamageInterestChanged?.Invoke());
        roundEndedHandlers = new EventChannel<RoundEndedEvent>(() => DamageInterestChanged?.Invoke());
        waveSpawnedHandlers = new EventChannel<WaveSpawnedEvent>(() => DamageInterestChanged?.Invoke());
        warheadStartedHandlers = new EventChannel<WarheadStartedEvent>(() => DamageInterestChanged?.Invoke());
        warheadDetonatedHandlers = new EventChannel<WarheadDetonatedEvent>(() => DamageInterestChanged?.Invoke());
        abilityUsedHandlers = new EventChannel<AbilityUsedEvent>(() => DamageInterestChanged?.Invoke());
        generatorStartedHandlers = new EventChannel<GeneratorStartedEvent>(() => DamageInterestChanged?.Invoke());
        generatorEngagedHandlers = new EventChannel<GeneratorEngagedEvent>(() => DamageInterestChanged?.Invoke());
        teslaShockedHandlers = new EventChannel<TeslaShockedEvent>(() => DamageInterestChanged?.Invoke());
        decontaminationPhaseChangedHandlers = new EventChannel<DecontaminationPhaseChangedEvent>(() => DamageInterestChanged?.Invoke());
        playerEscapedHandlers = new EventChannel<PlayerEscapedEvent>(() => DamageInterestChanged?.Invoke());
        playerTeleportedHandlers = new EventChannel<PlayerTeleportedEvent>(() => DamageInterestChanged?.Invoke());
        adminToyInteractedHandlers = new EventChannel<AdminToyInteractedEvent>(() => DamageInterestChanged?.Invoke());
        landlineUsedHandlers = new EventChannel<LandlineUsedEvent>(() => DamageInterestChanged?.Invoke());
        pocketDimensionCapturedHandlers = new EventChannel<PocketDimensionCapturedEvent>(() => DamageInterestChanged?.Invoke());
        pocketDimensionEscapedHandlers = new EventChannel<PocketDimensionEscapedEvent>(() => DamageInterestChanged?.Invoke());
        pocketDimensionFailedHandlers = new EventChannel<PocketDimensionFailedEvent>(() => DamageInterestChanged?.Invoke());
        intercomUsageStartedHandlers = new EventChannel<IntercomUsageStartedEvent>(() => DamageInterestChanged?.Invoke());
        intercomUsageEndedHandlers = new EventChannel<IntercomUsageEndedEvent>(() => DamageInterestChanged?.Invoke());
        scp914ActivatedHandlers = new EventChannel<Scp914ActivatedEvent>(() => DamageInterestChanged?.Invoke());
        throwableThrownHandlers = new EventChannel<ThrowableThrownEvent>(() => DamageInterestChanged?.Invoke());
        warheadCancelledHandlers = new EventChannel<WarheadCancelledEvent>(() => DamageInterestChanged?.Invoke());
        playerHandcuffedHandlers = new EventChannel<PlayerHandcuffedEvent>(() => DamageInterestChanged?.Invoke());
        playerHandcuffsRemovedHandlers = new EventChannel<PlayerHandcuffsRemovedEvent>(() => DamageInterestChanged?.Invoke());
        cassieAnnouncementQueuedHandlers = new EventChannel<CassieAnnouncementQueuedEvent>(() => DamageInterestChanged?.Invoke());
        spectatingTargetChangedHandlers = new EventChannel<SpectatingTargetChangedEvent>(() => DamageInterestChanged?.Invoke());
        radioToggledHandlers = new EventChannel<RadioToggledEvent>(() => DamageInterestChanged?.Invoke());
        warheadLeverToggledHandlers = new EventChannel<WarheadLeverToggledEvent>(() => DamageInterestChanged?.Invoke());
        generatorUnlockedHandlers = new EventChannel<GeneratorUnlockedEvent>(() => DamageInterestChanged?.Invoke());
        generatorDoorToggledHandlers = new EventChannel<GeneratorDoorToggledEvent>(() => DamageInterestChanged?.Invoke());
        generatorActivationStoppedHandlers = new EventChannel<GeneratorActivationStoppedEvent>(() => DamageInterestChanged?.Invoke());
        voiceChannelChangedHandlers = new EventChannel<VoiceChannelChangedEvent>(() => DamageInterestChanged?.Invoke());
        muteFlagsChangedHandlers = new EventChannel<MuteFlagsChangedEvent>(() => DamageInterestChanged?.Invoke());
        roundRestartRequestedHandlers = new EventChannel<RoundRestartRequestedEvent>(() => DamageInterestChanged?.Invoke());
        roundRestartedHandlers = new EventChannel<RoundRestartedEvent>(() => DamageInterestChanged?.Invoke());
        scp914KnobChangedHandlers = new EventChannel<Scp914KnobChangedEvent>(() => DamageInterestChanged?.Invoke());
        grenadeExplodedHandlers = new EventChannel<GrenadeExplodedEvent>(() => DamageInterestChanged?.Invoke());
        jailbirdAttackedHandlers = new EventChannel<JailbirdAttackedEvent>(() => DamageInterestChanged?.Invoke());
        jailbirdExplodedHandlers = new EventChannel<JailbirdExplodedEvent>(() => DamageInterestChanged?.Invoke());
        scp914CycleCompletedHandlers = new EventChannel<Scp914CycleCompletedEvent>(() => DamageInterestChanged?.Invoke());
        warheadPanelUnlockedHandlers = new EventChannel<WarheadPanelUnlockedEvent>(() => DamageInterestChanged?.Invoke());
        voiceStartedTransmittingHandlers = new EventChannel<VoiceStartedTransmittingEvent>(() => DamageInterestChanged?.Invoke());
        dryFiredHandlers = new EventChannel<DryFiredEvent>(() => DamageInterestChanged?.Invoke());
        microHidExplodedHandlers = new EventChannel<MicroHidExplodedEvent>(() => DamageInterestChanged?.Invoke());
        microHidWindDownHandlers = new EventChannel<MicroHidWindDownEvent>(() => DamageInterestChanged?.Invoke());
        beforeCustomEffectAppliedHandlers = new EventChannel<BeforeCustomEffectAppliedEvent>(() => DamageInterestChanged?.Invoke());
        customEffectAppliedHandlers = new EventChannel<CustomEffectAppliedEvent>(() => DamageInterestChanged?.Invoke());
        customEffectRemovedHandlers = new EventChannel<CustomEffectRemovedEvent>(() => DamageInterestChanged?.Invoke());
        customEffectTickedHandlers = new EventChannel<CustomEffectTickedEvent>(() => DamageInterestChanged?.Invoke());
    }

    public IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0) =>
        roleChanged.Subscribe(handler, priority);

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
        diedHandlers.Subscribe(handler, priority);

    public IDisposable PlayerHealed(Action<PlayerHealedEvent> handler, int priority = 0) =>
        healedHandlers.Subscribe(handler, priority);

    public IDisposable EffectStateChanged(Action<EffectStateChangedEvent> handler, int priority = 0) =>
        effectHandlers.Subscribe(handler, priority);

    public IDisposable ConnectionOpening(Action<ConnectionOpeningEvent> handler, int priority = 0) =>
        connectionOpeningHandlers.Subscribe(handler, priority);

    public IDisposable ConnectionOpened(Action<ConnectionEvent> handler, int priority = 0) =>
        connectionOpenedHandlers.Subscribe(handler, priority);

    public IDisposable ConnectionClosed(Action<ConnectionEvent> handler, int priority = 0) =>
        connectionClosedHandlers.Subscribe(handler, priority);

    public IDisposable ItemPickedUp(Action<ItemPickedUpEvent> handler, int priority = 0) =>
        itemPickedUpHandlers.Subscribe(handler, priority);

    public IDisposable ItemDropped(Action<ItemDroppedEvent> handler, int priority = 0) =>
        itemDroppedHandlers.Subscribe(handler, priority);

    public IDisposable ItemSelected(Action<ItemSelectedEvent> handler, int priority = 0) =>
        itemSelectedHandlers.Subscribe(handler, priority);

    public IDisposable ItemRemoved(Action<ItemRemovedEvent> handler, int priority = 0) =>
        itemRemovedHandlers.Subscribe(handler, priority);

    public IDisposable ItemUseStarted(Action<ItemUseStartedEvent> handler, int priority = 0) =>
        itemUseStartedHandlers.Subscribe(handler, priority);

    public IDisposable ItemUseActivated(Action<ItemUseActivatedEvent> handler, int priority = 0) =>
        itemUseActivatedHandlers.Subscribe(handler, priority);

    public IDisposable ItemUseCompleted(Action<ItemUseCompletedEvent> handler, int priority = 0) =>
        itemUseCompletedHandlers.Subscribe(handler, priority);

    public IDisposable ItemUseCancelled(Action<ItemUseCancelledEvent> handler, int priority = 0) =>
        itemUseCancelledHandlers.Subscribe(handler, priority);

    public IDisposable ShotFired(Action<ShotFiredEvent> handler, int priority = 0) =>
        shotFiredHandlers.Subscribe(handler, priority);

    public IDisposable AttachmentChanged(Action<AttachmentChangedEvent> handler, int priority = 0) =>
        attachmentChangedHandlers.Subscribe(handler, priority);

    public IDisposable ReloadStarted(Action<ReloadStartedEvent> handler, int priority = 0) =>
        reloadStartedHandlers.Subscribe(handler, priority);

    public IDisposable ReloadCompleted(Action<ReloadCompletedEvent> handler, int priority = 0) =>
        reloadCompletedHandlers.Subscribe(handler, priority);

    public IDisposable ReloadCancelled(Action<ReloadCancelledEvent> handler, int priority = 0) =>
        reloadCancelledHandlers.Subscribe(handler, priority);

    public IDisposable DoorInteracted(Action<DoorInteractedEvent> handler, int priority = 0) =>
        doorInteractedHandlers.Subscribe(handler, priority);

    public IDisposable ElevatorUsed(Action<ElevatorUsedEvent> handler, int priority = 0) =>
        elevatorUsedHandlers.Subscribe(handler, priority);

    public IDisposable LockerToggled(Action<LockerToggledEvent> handler, int priority = 0) =>
        lockerToggledHandlers.Subscribe(handler, priority);

    public IDisposable RoundStarted(Action<RoundStartedEvent> handler, int priority = 0) =>
        roundStartedHandlers.Subscribe(handler, priority);

    public IDisposable WaitingForPlayersEntered(Action<WaitingForPlayersEnteredEvent> handler, int priority = 0) =>
        lobbyEntryHandlers.Subscribe(handler, priority);

    public IDisposable RoundEnded(Action<RoundEndedEvent> handler, int priority = 0) =>
        roundEndedHandlers.Subscribe(handler, priority);

    public IDisposable WaveSpawned(Action<WaveSpawnedEvent> handler, int priority = 0) =>
        waveSpawnedHandlers.Subscribe(handler, priority);

    public IDisposable WarheadStarted(Action<WarheadStartedEvent> handler, int priority = 0) =>
        warheadStartedHandlers.Subscribe(handler, priority);

    public IDisposable WarheadDetonated(Action<WarheadDetonatedEvent> handler, int priority = 0) =>
        warheadDetonatedHandlers.Subscribe(handler, priority);

    public IDisposable AbilityUsed(Action<AbilityUsedEvent> handler, int priority = 0) =>
        abilityUsedHandlers.Subscribe(handler, priority);

    public IDisposable GeneratorStarted(Action<GeneratorStartedEvent> handler, int priority = 0) =>
        generatorStartedHandlers.Subscribe(handler, priority);

    public IDisposable GeneratorEngaged(Action<GeneratorEngagedEvent> handler, int priority = 0) =>
        generatorEngagedHandlers.Subscribe(handler, priority);

    public IDisposable TeslaShocked(Action<TeslaShockedEvent> handler, int priority = 0) =>
        teslaShockedHandlers.Subscribe(handler, priority);

    public IDisposable DecontaminationPhaseChanged(Action<DecontaminationPhaseChangedEvent> handler, int priority = 0) =>
        decontaminationPhaseChangedHandlers.Subscribe(handler, priority);

    public IDisposable PlayerEscaped(Action<PlayerEscapedEvent> handler, int priority = 0) =>
        playerEscapedHandlers.Subscribe(handler, priority);

    public IDisposable PlayerTeleported(Action<PlayerTeleportedEvent> handler, int priority = 0) =>
        playerTeleportedHandlers.Subscribe(handler, priority);

    public IDisposable AdminToyInteracted(Action<AdminToyInteractedEvent> handler, int priority = 0) =>
        adminToyInteractedHandlers.Subscribe(handler, priority);

    public IDisposable AudioLogPlaybackStarted(Action<AudioLogPlaybackStartedEvent> handler, int priority = 0) =>
        audioLogPlaybackHandlers.Subscribe(handler, priority);

    public IDisposable LandlineUsed(Action<LandlineUsedEvent> handler, int priority = 0) =>
        landlineUsedHandlers.Subscribe(handler, priority);

    public IDisposable PocketDimensionCaptured(Action<PocketDimensionCapturedEvent> handler, int priority = 0) =>
        pocketDimensionCapturedHandlers.Subscribe(handler, priority);

    public IDisposable PocketDimensionEscaped(Action<PocketDimensionEscapedEvent> handler, int priority = 0) =>
        pocketDimensionEscapedHandlers.Subscribe(handler, priority);

    public IDisposable PocketDimensionFailed(Action<PocketDimensionFailedEvent> handler, int priority = 0) =>
        pocketDimensionFailedHandlers.Subscribe(handler, priority);

    public IDisposable IntercomUsageStarted(Action<IntercomUsageStartedEvent> handler, int priority = 0) =>
        intercomUsageStartedHandlers.Subscribe(handler, priority);

    public IDisposable IntercomUsageEnded(Action<IntercomUsageEndedEvent> handler, int priority = 0) =>
        intercomUsageEndedHandlers.Subscribe(handler, priority);

    public IDisposable Scp914Activated(Action<Scp914ActivatedEvent> handler, int priority = 0) =>
        scp914ActivatedHandlers.Subscribe(handler, priority);

    public IDisposable ThrowableThrown(Action<ThrowableThrownEvent> handler, int priority = 0) =>
        throwableThrownHandlers.Subscribe(handler, priority);

    public IDisposable WarheadCancelled(Action<WarheadCancelledEvent> handler, int priority = 0) =>
        warheadCancelledHandlers.Subscribe(handler, priority);

    public IDisposable PlayerHandcuffed(Action<PlayerHandcuffedEvent> handler, int priority = 0) =>
        playerHandcuffedHandlers.Subscribe(handler, priority);

    public IDisposable PlayerHandcuffsRemoved(Action<PlayerHandcuffsRemovedEvent> handler, int priority = 0) =>
        playerHandcuffsRemovedHandlers.Subscribe(handler, priority);

    public IDisposable CassieAnnouncementQueued(Action<CassieAnnouncementQueuedEvent> handler, int priority = 0) =>
        cassieAnnouncementQueuedHandlers.Subscribe(handler, priority);

    public IDisposable SpectatingTargetChanged(Action<SpectatingTargetChangedEvent> handler, int priority = 0) =>
        spectatingTargetChangedHandlers.Subscribe(handler, priority);

    public IDisposable RadioToggled(Action<RadioToggledEvent> handler, int priority = 0) =>
        radioToggledHandlers.Subscribe(handler, priority);

    public IDisposable WarheadLeverToggled(Action<WarheadLeverToggledEvent> handler, int priority = 0) =>
        warheadLeverToggledHandlers.Subscribe(handler, priority);

    public IDisposable GeneratorUnlocked(Action<GeneratorUnlockedEvent> handler, int priority = 0) =>
        generatorUnlockedHandlers.Subscribe(handler, priority);

    public IDisposable GeneratorDoorToggled(Action<GeneratorDoorToggledEvent> handler, int priority = 0) =>
        generatorDoorToggledHandlers.Subscribe(handler, priority);

    public IDisposable GeneratorActivationStopped(Action<GeneratorActivationStoppedEvent> handler, int priority = 0) =>
        generatorActivationStoppedHandlers.Subscribe(handler, priority);

    public IDisposable VoiceChannelChanged(Action<VoiceChannelChangedEvent> handler, int priority = 0) =>
        voiceChannelChangedHandlers.Subscribe(handler, priority);

    public IDisposable MuteFlagsChanged(Action<MuteFlagsChangedEvent> handler, int priority = 0) =>
        muteFlagsChangedHandlers.Subscribe(handler, priority);

    public IDisposable RoundRestartRequested(Action<RoundRestartRequestedEvent> handler, int priority = 0) =>
        roundRestartRequestedHandlers.Subscribe(handler, priority);

    public IDisposable RoundRestarted(Action<RoundRestartedEvent> handler, int priority = 0) =>
        roundRestartedHandlers.Subscribe(handler, priority);

    public IDisposable Scp914KnobChanged(Action<Scp914KnobChangedEvent> handler, int priority = 0) =>
        scp914KnobChangedHandlers.Subscribe(handler, priority);

    public IDisposable GrenadeExploded(Action<GrenadeExplodedEvent> handler, int priority = 0) =>
        grenadeExplodedHandlers.Subscribe(handler, priority);

    public IDisposable JailbirdAttacked(Action<JailbirdAttackedEvent> handler, int priority = 0) =>
        jailbirdAttackedHandlers.Subscribe(handler, priority);

    public IDisposable JailbirdExploded(Action<JailbirdExplodedEvent> handler, int priority = 0) =>
        jailbirdExplodedHandlers.Subscribe(handler, priority);

    public IDisposable Scp914CycleCompleted(Action<Scp914CycleCompletedEvent> handler, int priority = 0) =>
        scp914CycleCompletedHandlers.Subscribe(handler, priority);

    public IDisposable WarheadPanelUnlocked(Action<WarheadPanelUnlockedEvent> handler, int priority = 0) =>
        warheadPanelUnlockedHandlers.Subscribe(handler, priority);

    public IDisposable VoiceStartedTransmitting(Action<VoiceStartedTransmittingEvent> handler, int priority = 0) =>
        voiceStartedTransmittingHandlers.Subscribe(handler, priority);

    public IDisposable DryFired(Action<DryFiredEvent> handler, int priority = 0) =>
        dryFiredHandlers.Subscribe(handler, priority);

    public IDisposable MicroHidExploded(Action<MicroHidExplodedEvent> handler, int priority = 0) =>
        microHidExplodedHandlers.Subscribe(handler, priority);

    public IDisposable MicroHidWindDown(Action<MicroHidWindDownEvent> handler, int priority = 0) =>
        microHidWindDownHandlers.Subscribe(handler, priority);

    public IDisposable BeforeCustomEffectApplied(Action<BeforeCustomEffectAppliedEvent> handler, int priority = 0) =>
        beforeCustomEffectAppliedHandlers.Subscribe(handler, priority);

    public IDisposable CustomEffectApplied(Action<CustomEffectAppliedEvent> handler, int priority = 0) =>
        customEffectAppliedHandlers.Subscribe(handler, priority);

    public IDisposable CustomEffectRemoved(Action<CustomEffectRemovedEvent> handler, int priority = 0) =>
        customEffectRemovedHandlers.Subscribe(handler, priority);

    public IDisposable CustomEffectTicked(Action<CustomEffectTickedEvent> handler, int priority = 0) =>
        customEffectTickedHandlers.Subscribe(handler, priority);

    internal bool HasRoleChangedSubscribers => roleChanged.HasSubscribers;
    internal bool HasDamageSubscribers => damageHandlers.HasSubscribers;
    internal bool HasBeforeRoleSubscribers => roleChangeHandlers.HasSubscribers;
    internal bool HasDiedSubscribers => diedHandlers.HasSubscribers;
    internal bool HasHealedSubscribers => healedHandlers.HasSubscribers;
    internal bool HasEffectSubscribers => effectHandlers.HasSubscribers;
    internal bool HasConnectionOpeningSubscribers => connectionOpeningHandlers.HasSubscribers;
    internal bool HasConnectionOpenedSubscribers => connectionOpenedHandlers.HasSubscribers;
    internal bool HasConnectionClosedSubscribers => connectionClosedHandlers.HasSubscribers;
    internal bool HasItemPickedUpSubscribers => itemPickedUpHandlers.HasSubscribers;
    internal bool HasItemDroppedSubscribers => itemDroppedHandlers.HasSubscribers;
    internal bool HasItemSelectedSubscribers => itemSelectedHandlers.HasSubscribers;
    internal bool HasItemRemovedSubscribers => itemRemovedHandlers.HasSubscribers;
    internal bool HasItemUseSubscribers =>
        itemUseStartedHandlers.HasSubscribers || itemUseActivatedHandlers.HasSubscribers
        || itemUseCompletedHandlers.HasSubscribers || itemUseCancelledHandlers.HasSubscribers;
    internal bool HasItemUseStartedSubscribers => itemUseStartedHandlers.HasSubscribers;
    internal bool HasItemUseActivatedSubscribers => itemUseActivatedHandlers.HasSubscribers;
    internal bool HasItemUseCompletedSubscribers => itemUseCompletedHandlers.HasSubscribers;
    internal bool HasItemUseCancelledSubscribers => itemUseCancelledHandlers.HasSubscribers;
    internal bool HasShotFiredSubscribers => shotFiredHandlers.HasSubscribers;
    internal bool HasAttachmentChangedSubscribers => attachmentChangedHandlers.HasSubscribers;
    internal bool HasReloadSubscribers =>
        reloadStartedHandlers.HasSubscribers || reloadCompletedHandlers.HasSubscribers
        || reloadCancelledHandlers.HasSubscribers;
    internal bool HasReloadStartedSubscribers => reloadStartedHandlers.HasSubscribers;
    internal bool HasReloadCompletedSubscribers => reloadCompletedHandlers.HasSubscribers;
    internal bool HasReloadCancelledSubscribers => reloadCancelledHandlers.HasSubscribers;
    internal bool HasDoorInteractedSubscribers => doorInteractedHandlers.HasSubscribers;
    internal bool HasElevatorUsedSubscribers => elevatorUsedHandlers.HasSubscribers;
    internal bool HasLockerToggledSubscribers => lockerToggledHandlers.HasSubscribers;
    internal bool HasRoundStartedSubscribers => roundStartedHandlers.HasSubscribers;
    internal bool HasWaitingForPlayersEnteredSubscribers => lobbyEntryHandlers.HasSubscribers;
    internal bool HasRoundEndedSubscribers => roundEndedHandlers.HasSubscribers;
    internal bool HasWaveSpawnedSubscribers => waveSpawnedHandlers.HasSubscribers;
    internal bool HasWarheadSubscribers =>
        warheadStartedHandlers.HasSubscribers || warheadDetonatedHandlers.HasSubscribers;
    internal bool HasWarheadStartedSubscribers => warheadStartedHandlers.HasSubscribers;
    internal bool HasWarheadDetonatedSubscribers => warheadDetonatedHandlers.HasSubscribers;
    internal bool HasAbilityUsedSubscribers => abilityUsedHandlers.HasSubscribers;
    internal bool HasGeneratorStartedSubscribers => generatorStartedHandlers.HasSubscribers;
    internal bool HasGeneratorEngagedSubscribers => generatorEngagedHandlers.HasSubscribers;
    internal bool HasTeslaShockedSubscribers => teslaShockedHandlers.HasSubscribers;
    internal bool HasDecontaminationPhaseChangedSubscribers => decontaminationPhaseChangedHandlers.HasSubscribers;
    internal bool HasPlayerEscapedSubscribers => playerEscapedHandlers.HasSubscribers;
    internal bool HasPlayerTeleportedSubscribers => playerTeleportedHandlers.HasSubscribers;
    internal bool HasAdminToyInteractedSubscribers => adminToyInteractedHandlers.HasSubscribers;
    internal bool HasAudioLogPlaybackStartedSubscribers => audioLogPlaybackHandlers.HasSubscribers;
    internal bool HasLandlineUsedSubscribers => landlineUsedHandlers.HasSubscribers;
    internal bool HasPocketDimensionCapturedSubscribers => pocketDimensionCapturedHandlers.HasSubscribers;
    internal bool HasPocketDimensionEscapedSubscribers => pocketDimensionEscapedHandlers.HasSubscribers;
    internal bool HasPocketDimensionFailedSubscribers => pocketDimensionFailedHandlers.HasSubscribers;
    internal bool HasIntercomUsageStartedSubscribers => intercomUsageStartedHandlers.HasSubscribers;
    internal bool HasIntercomUsageEndedSubscribers => intercomUsageEndedHandlers.HasSubscribers;
    internal bool HasScp914ActivatedSubscribers => scp914ActivatedHandlers.HasSubscribers;
    internal bool HasThrowableThrownSubscribers => throwableThrownHandlers.HasSubscribers;
    internal bool HasWarheadCancelledSubscribers => warheadCancelledHandlers.HasSubscribers;
    internal bool HasPlayerHandcuffedSubscribers => playerHandcuffedHandlers.HasSubscribers;
    internal bool HasPlayerHandcuffsRemovedSubscribers => playerHandcuffsRemovedHandlers.HasSubscribers;
    internal bool HasCassieAnnouncementQueuedSubscribers => cassieAnnouncementQueuedHandlers.HasSubscribers;
    internal bool HasSpectatingTargetChangedSubscribers => spectatingTargetChangedHandlers.HasSubscribers;
    internal bool HasRadioToggledSubscribers => radioToggledHandlers.HasSubscribers;
    internal bool HasWarheadLeverToggledSubscribers => warheadLeverToggledHandlers.HasSubscribers;
    internal bool HasGeneratorUnlockedSubscribers => generatorUnlockedHandlers.HasSubscribers;
    internal bool HasGeneratorDoorToggledSubscribers => generatorDoorToggledHandlers.HasSubscribers;
    internal bool HasGeneratorActivationStoppedSubscribers => generatorActivationStoppedHandlers.HasSubscribers;
    internal bool HasVoiceChannelChangedSubscribers => voiceChannelChangedHandlers.HasSubscribers;
    internal bool HasMuteFlagsChangedSubscribers => muteFlagsChangedHandlers.HasSubscribers;
    internal bool HasRoundRestartRequestedSubscribers => roundRestartRequestedHandlers.HasSubscribers;
    internal bool HasRoundRestartedSubscribers => roundRestartedHandlers.HasSubscribers;
    internal bool HasScp914KnobChangedSubscribers => scp914KnobChangedHandlers.HasSubscribers;
    internal bool HasGrenadeExplodedSubscribers => grenadeExplodedHandlers.HasSubscribers;
    internal bool HasJailbirdAttackedSubscribers => jailbirdAttackedHandlers.HasSubscribers;
    internal bool HasJailbirdExplodedSubscribers => jailbirdExplodedHandlers.HasSubscribers;
    internal bool HasScp914CycleCompletedSubscribers => scp914CycleCompletedHandlers.HasSubscribers;
    internal bool HasWarheadPanelUnlockedSubscribers => warheadPanelUnlockedHandlers.HasSubscribers;
    internal bool HasVoiceStartedTransmittingSubscribers => voiceStartedTransmittingHandlers.HasSubscribers;
    internal bool HasDryFiredSubscribers => dryFiredHandlers.HasSubscribers;
    internal bool HasMicroHidExplodedSubscribers => microHidExplodedHandlers.HasSubscribers;
    internal bool HasMicroHidWindDownSubscribers => microHidWindDownHandlers.HasSubscribers;
    internal bool HasBeforeCustomEffectAppliedSubscribers => beforeCustomEffectAppliedHandlers.HasSubscribers;
    internal bool HasCustomEffectAppliedSubscribers => customEffectAppliedHandlers.HasSubscribers;
    internal bool HasCustomEffectRemovedSubscribers => customEffectRemovedHandlers.HasSubscribers;
    internal bool HasCustomEffectTickedSubscribers => customEffectTickedHandlers.HasSubscribers;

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

    internal void DispatchRoleChanged(RoleChangedEvent value, Action<Exception> onError) =>
        roleChanged.Dispatch(value, onError);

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

    internal void DispatchDied(PlayerDiedEvent value, Action<Exception> onError) =>
        diedHandlers.Dispatch(value, onError);

    internal void DispatchHealed(PlayerHealedEvent value, Action<Exception> onError) =>
        healedHandlers.Dispatch(value, onError);

    internal void DispatchEffect(EffectStateChangedEvent value, Action<Exception> onError) =>
        effectHandlers.Dispatch(value, onError);

    internal void DispatchConnectionOpening(ConnectionOpeningEvent value, Action<Exception> onError) =>
        connectionOpeningHandlers.DispatchStaged(value,
            static args => args.IsCancelled,
            static (args, state) => args.RestoreState(state),
            onError);

    internal void DispatchConnectionOpened(ConnectionEvent value, Action<Exception> onError) =>
        connectionOpenedHandlers.Dispatch(value, onError);

    internal void DispatchConnectionClosed(ConnectionEvent value, Action<Exception> onError) =>
        connectionClosedHandlers.Dispatch(value, onError);

    internal void DispatchItemPickedUp(ItemPickedUpEvent value, Action<Exception> onError) =>
        itemPickedUpHandlers.Dispatch(value, onError);

    internal void DispatchItemDropped(ItemDroppedEvent value, Action<Exception> onError) =>
        itemDroppedHandlers.Dispatch(value, onError);

    internal void DispatchItemSelected(ItemSelectedEvent value, Action<Exception> onError) =>
        itemSelectedHandlers.Dispatch(value, onError);

    internal void DispatchItemRemoved(ItemRemovedEvent value, Action<Exception> onError) =>
        itemRemovedHandlers.Dispatch(value, onError);

    internal void DispatchItemUseStarted(ItemUseStartedEvent value, Action<Exception> onError) =>
        itemUseStartedHandlers.Dispatch(value, onError);

    internal void DispatchItemUseActivated(ItemUseActivatedEvent value, Action<Exception> onError) =>
        itemUseActivatedHandlers.Dispatch(value, onError);

    internal void DispatchItemUseCompleted(ItemUseCompletedEvent value, Action<Exception> onError) =>
        itemUseCompletedHandlers.Dispatch(value, onError);

    internal void DispatchItemUseCancelled(ItemUseCancelledEvent value, Action<Exception> onError) =>
        itemUseCancelledHandlers.Dispatch(value, onError);

    internal void DispatchShotFired(ShotFiredEvent value, Action<Exception> onError) =>
        shotFiredHandlers.Dispatch(value, onError);

    internal void DispatchAttachmentChanged(AttachmentChangedEvent value, Action<Exception> onError) =>
        attachmentChangedHandlers.Dispatch(value, onError);

    internal void DispatchReloadStarted(ReloadStartedEvent value, Action<Exception> onError) =>
        reloadStartedHandlers.Dispatch(value, onError);

    internal void DispatchReloadCompleted(ReloadCompletedEvent value, Action<Exception> onError) =>
        reloadCompletedHandlers.Dispatch(value, onError);

    internal void DispatchReloadCancelled(ReloadCancelledEvent value, Action<Exception> onError) =>
        reloadCancelledHandlers.Dispatch(value, onError);

    internal void DispatchDoorInteracted(DoorInteractedEvent value, Action<Exception> onError) =>
        doorInteractedHandlers.Dispatch(value, onError);

    internal void DispatchElevatorUsed(ElevatorUsedEvent value, Action<Exception> onError) =>
        elevatorUsedHandlers.Dispatch(value, onError);

    internal void DispatchLockerToggled(LockerToggledEvent value, Action<Exception> onError) =>
        lockerToggledHandlers.Dispatch(value, onError);

    internal void DispatchRoundStarted(RoundStartedEvent value, Action<Exception> onError) =>
        roundStartedHandlers.Dispatch(value, onError);
    internal void DispatchWaitingForPlayersEntered(WaitingForPlayersEnteredEvent value, Action<Exception> onError) =>
        lobbyEntryHandlers.Dispatch(value, onError);

    internal void DispatchRoundEnded(RoundEndedEvent value, Action<Exception> onError) =>
        roundEndedHandlers.Dispatch(value, onError);

    internal void DispatchWaveSpawned(WaveSpawnedEvent value, Action<Exception> onError) =>
        waveSpawnedHandlers.Dispatch(value, onError);

    internal void DispatchWarheadStarted(WarheadStartedEvent value, Action<Exception> onError) =>
        warheadStartedHandlers.Dispatch(value, onError);

    internal void DispatchWarheadDetonated(WarheadDetonatedEvent value, Action<Exception> onError) =>
        warheadDetonatedHandlers.Dispatch(value, onError);

    internal void DispatchAbilityUsed(AbilityUsedEvent value, Action<Exception> onError) =>
        abilityUsedHandlers.Dispatch(value, onError);

    internal void DispatchGeneratorStarted(GeneratorStartedEvent value, Action<Exception> onError) =>
        generatorStartedHandlers.Dispatch(value, onError);

    internal void DispatchGeneratorEngaged(GeneratorEngagedEvent value, Action<Exception> onError) =>
        generatorEngagedHandlers.Dispatch(value, onError);

    internal void DispatchTeslaShocked(TeslaShockedEvent value, Action<Exception> onError) =>
        teslaShockedHandlers.Dispatch(value, onError);

    internal void DispatchDecontaminationPhaseChanged(DecontaminationPhaseChangedEvent value, Action<Exception> onError) =>
        decontaminationPhaseChangedHandlers.Dispatch(value, onError);

    internal void DispatchPlayerEscaped(PlayerEscapedEvent value, Action<Exception> onError) =>
        playerEscapedHandlers.Dispatch(value, onError);
    internal void DispatchPlayerTeleported(PlayerTeleportedEvent value, Action<Exception> onError) =>
        playerTeleportedHandlers.Dispatch(value, onError);
    internal void DispatchAdminToyInteracted(AdminToyInteractedEvent value, Action<Exception> onError) =>
        adminToyInteractedHandlers.Dispatch(value, onError);
    internal void DispatchAudioLogPlaybackStarted(AudioLogPlaybackStartedEvent value, Action<Exception> onError) =>
        audioLogPlaybackHandlers.Dispatch(value, onError);

    internal void DispatchLandlineUsed(LandlineUsedEvent value, Action<Exception> onError) =>
        landlineUsedHandlers.Dispatch(value, onError);
    internal void DispatchPocketDimensionCaptured(PocketDimensionCapturedEvent value, Action<Exception> onError) =>
        pocketDimensionCapturedHandlers.Dispatch(value, onError);
    internal void DispatchPocketDimensionEscaped(PocketDimensionEscapedEvent value, Action<Exception> onError) =>
        pocketDimensionEscapedHandlers.Dispatch(value, onError);
    internal void DispatchPocketDimensionFailed(PocketDimensionFailedEvent value, Action<Exception> onError) =>
        pocketDimensionFailedHandlers.Dispatch(value, onError);
    internal void DispatchIntercomUsageStarted(IntercomUsageStartedEvent value, Action<Exception> onError) =>
        intercomUsageStartedHandlers.Dispatch(value, onError);
    internal void DispatchIntercomUsageEnded(IntercomUsageEndedEvent value, Action<Exception> onError) =>
        intercomUsageEndedHandlers.Dispatch(value, onError);
    internal void DispatchScp914Activated(Scp914ActivatedEvent value, Action<Exception> onError) =>
        scp914ActivatedHandlers.Dispatch(value, onError);
    internal void DispatchThrowableThrown(ThrowableThrownEvent value, Action<Exception> onError) =>
        throwableThrownHandlers.Dispatch(value, onError);
    internal void DispatchWarheadCancelled(WarheadCancelledEvent value, Action<Exception> onError) =>
        warheadCancelledHandlers.Dispatch(value, onError);

    internal void DispatchPlayerHandcuffed(PlayerHandcuffedEvent value, Action<Exception> onError) =>
        playerHandcuffedHandlers.Dispatch(value, onError);
    internal void DispatchPlayerHandcuffsRemoved(PlayerHandcuffsRemovedEvent value, Action<Exception> onError) =>
        playerHandcuffsRemovedHandlers.Dispatch(value, onError);
    internal void DispatchCassieAnnouncementQueued(CassieAnnouncementQueuedEvent value, Action<Exception> onError) =>
        cassieAnnouncementQueuedHandlers.Dispatch(value, onError);
    internal void DispatchSpectatingTargetChanged(SpectatingTargetChangedEvent value, Action<Exception> onError) =>
        spectatingTargetChangedHandlers.Dispatch(value, onError);
    internal void DispatchRadioToggled(RadioToggledEvent value, Action<Exception> onError) =>
        radioToggledHandlers.Dispatch(value, onError);
    internal void DispatchWarheadLeverToggled(WarheadLeverToggledEvent value, Action<Exception> onError) =>
        warheadLeverToggledHandlers.Dispatch(value, onError);
    internal void DispatchGeneratorUnlocked(GeneratorUnlockedEvent value, Action<Exception> onError) =>
        generatorUnlockedHandlers.Dispatch(value, onError);
    internal void DispatchGeneratorDoorToggled(GeneratorDoorToggledEvent value, Action<Exception> onError) =>
        generatorDoorToggledHandlers.Dispatch(value, onError);
    internal void DispatchGeneratorActivationStopped(GeneratorActivationStoppedEvent value, Action<Exception> onError) =>
        generatorActivationStoppedHandlers.Dispatch(value, onError);

    internal void DispatchVoiceChannelChanged(VoiceChannelChangedEvent value, Action<Exception> onError) =>
        voiceChannelChangedHandlers.Dispatch(value, onError);
    internal void DispatchMuteFlagsChanged(MuteFlagsChangedEvent value, Action<Exception> onError) =>
        muteFlagsChangedHandlers.Dispatch(value, onError);
    internal void DispatchRoundRestartRequested(RoundRestartRequestedEvent value, Action<Exception> onError) =>
        roundRestartRequestedHandlers.Dispatch(value, onError);
    internal void DispatchRoundRestarted(RoundRestartedEvent value, Action<Exception> onError) =>
        roundRestartedHandlers.Dispatch(value, onError);
    internal void DispatchScp914KnobChanged(Scp914KnobChangedEvent value, Action<Exception> onError) =>
        scp914KnobChangedHandlers.Dispatch(value, onError);
    internal void DispatchGrenadeExploded(GrenadeExplodedEvent value, Action<Exception> onError) =>
        grenadeExplodedHandlers.Dispatch(value, onError);

    internal void DispatchJailbirdAttacked(JailbirdAttackedEvent value, Action<Exception> onError) =>
        jailbirdAttackedHandlers.Dispatch(value, onError);
    internal void DispatchJailbirdExploded(JailbirdExplodedEvent value, Action<Exception> onError) =>
        jailbirdExplodedHandlers.Dispatch(value, onError);
    internal void DispatchScp914CycleCompleted(Scp914CycleCompletedEvent value, Action<Exception> onError) =>
        scp914CycleCompletedHandlers.Dispatch(value, onError);
    internal void DispatchWarheadPanelUnlocked(WarheadPanelUnlockedEvent value, Action<Exception> onError) =>
        warheadPanelUnlockedHandlers.Dispatch(value, onError);
    internal void DispatchVoiceStartedTransmitting(VoiceStartedTransmittingEvent value, Action<Exception> onError) =>
        voiceStartedTransmittingHandlers.Dispatch(value, onError);

    internal void DispatchDryFired(DryFiredEvent value, Action<Exception> onError) =>
        dryFiredHandlers.Dispatch(value, onError);
    internal void DispatchMicroHidExploded(MicroHidExplodedEvent value, Action<Exception> onError) =>
        microHidExplodedHandlers.Dispatch(value, onError);
    internal void DispatchMicroHidWindDown(MicroHidWindDownEvent value, Action<Exception> onError) =>
        microHidWindDownHandlers.Dispatch(value, onError);

    internal void DispatchBeforeCustomEffectApplied(BeforeCustomEffectAppliedEvent value, Action<Exception> onError) =>
        beforeCustomEffectAppliedHandlers.DispatchStaged(value,
            static args => (args.Intensity, args.DurationSeconds, args.HealPerSecond, args.IsCancelled),
            static (args, state) => args.RestoreState(state.Intensity, state.DurationSeconds, state.HealPerSecond, state.IsCancelled),
            onError,
            static (args, _) => float.IsFinite(args.Intensity) && args.Intensity is >= 0 and <= BeforeCustomEffectAppliedEvent.MaxIntensity
                && float.IsFinite(args.DurationSeconds) && args.DurationSeconds is > 0 and <= BeforeCustomEffectAppliedEvent.MaxDurationSeconds
                && float.IsFinite(args.HealPerSecond) && args.HealPerSecond is >= 0 and <= BeforeCustomEffectAppliedEvent.MaxHealPerSecond);

    internal void DispatchCustomEffectApplied(CustomEffectAppliedEvent value, Action<Exception> onError) =>
        customEffectAppliedHandlers.Dispatch(value, onError);
    internal void DispatchCustomEffectRemoved(CustomEffectRemovedEvent value, Action<Exception> onError) =>
        customEffectRemovedHandlers.Dispatch(value, onError);
    internal void DispatchCustomEffectTicked(CustomEffectTickedEvent value, Action<Exception> onError) =>
        customEffectTickedHandlers.Dispatch(value, onError);

    internal void Clear()
    {
        roleChanged.Clear();
        playerAdded.Clear();
        playerJoined.Clear();
        playerLeaving.Clear();
        damageHandlers.Clear();
        roleChangeHandlers.Clear();
        diedHandlers.Clear();
        healedHandlers.Clear();
        effectHandlers.Clear();
        connectionOpeningHandlers.Clear();
        connectionOpenedHandlers.Clear();
        connectionClosedHandlers.Clear();
        itemPickedUpHandlers.Clear();
        itemDroppedHandlers.Clear();
        itemSelectedHandlers.Clear();
        itemRemovedHandlers.Clear();
        itemUseStartedHandlers.Clear();
        itemUseActivatedHandlers.Clear();
        itemUseCompletedHandlers.Clear();
        itemUseCancelledHandlers.Clear();
        shotFiredHandlers.Clear();
        attachmentChangedHandlers.Clear();
        reloadStartedHandlers.Clear();
        reloadCompletedHandlers.Clear();
        reloadCancelledHandlers.Clear();
        doorInteractedHandlers.Clear();
        elevatorUsedHandlers.Clear();
        lockerToggledHandlers.Clear();
        roundStartedHandlers.Clear();
        lobbyEntryHandlers.Clear();
        roundEndedHandlers.Clear();
        waveSpawnedHandlers.Clear();
        warheadStartedHandlers.Clear();
        warheadDetonatedHandlers.Clear();
        abilityUsedHandlers.Clear();
        generatorStartedHandlers.Clear();
        generatorEngagedHandlers.Clear();
        teslaShockedHandlers.Clear();
        decontaminationPhaseChangedHandlers.Clear();
        playerEscapedHandlers.Clear();
        playerTeleportedHandlers.Clear();
        adminToyInteractedHandlers.Clear();
        audioLogPlaybackHandlers.Clear();
        landlineUsedHandlers.Clear();
        pocketDimensionCapturedHandlers.Clear();
        pocketDimensionEscapedHandlers.Clear();
        pocketDimensionFailedHandlers.Clear();
        intercomUsageStartedHandlers.Clear();
        intercomUsageEndedHandlers.Clear();
        scp914ActivatedHandlers.Clear();
        throwableThrownHandlers.Clear();
        warheadCancelledHandlers.Clear();
        playerHandcuffedHandlers.Clear();
        playerHandcuffsRemovedHandlers.Clear();
        cassieAnnouncementQueuedHandlers.Clear();
        spectatingTargetChangedHandlers.Clear();
        radioToggledHandlers.Clear();
        warheadLeverToggledHandlers.Clear();
        generatorUnlockedHandlers.Clear();
        generatorDoorToggledHandlers.Clear();
        generatorActivationStoppedHandlers.Clear();
        voiceChannelChangedHandlers.Clear();
        muteFlagsChangedHandlers.Clear();
        roundRestartRequestedHandlers.Clear();
        roundRestartedHandlers.Clear();
        scp914KnobChangedHandlers.Clear();
        grenadeExplodedHandlers.Clear();
        jailbirdAttackedHandlers.Clear();
        jailbirdExplodedHandlers.Clear();
        scp914CycleCompletedHandlers.Clear();
        warheadPanelUnlockedHandlers.Clear();
        voiceStartedTransmittingHandlers.Clear();
        dryFiredHandlers.Clear();
        microHidExplodedHandlers.Clear();
        microHidWindDownHandlers.Clear();
        beforeCustomEffectAppliedHandlers.Clear();
        customEffectAppliedHandlers.Clear();
        customEffectRemovedHandlers.Clear();
        customEffectTickedHandlers.Clear();
        scp914Outcome.Clear();
        firearmAds.Clear();
        scp049Resurrection.Clear();
    }
}
