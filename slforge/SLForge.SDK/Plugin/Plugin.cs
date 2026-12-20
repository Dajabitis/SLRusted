using System.Reflection;
using System.Text.Json;

namespace SLForge.SDK.Plugin;

/// <summary>Scoped, prefixed plugin logger. Writes to the server error log.</summary>
public sealed class PluginLogger
{
    readonly Func<string> prefix;
    internal PluginLogger(Func<string> prefix) => this.prefix = prefix;

    void Write(string level, string message)
    {
        ArgumentNullException.ThrowIfNull(message);
        if (message.Length > 4096) message = message[..4096];
        Console.Error.WriteLine($"[SLForge:{prefix()}] {level}: {message}");
    }

    public void Debug(string message) => Write("DEBUG", message);
    public void Info(string message) => Write("INFO", message);
    public void Warn(string message) => Write("WARN", message);
    public void Error(string message) => Write("ERROR", message);
}

/// <summary>A managed plugin instance. The host calls lifecycle methods serially.</summary>
public abstract partial class Plugin
{
    readonly PluginEventSubscriptions subscriptions;
    readonly PluginCommandRegistry commands;
    readonly PluginCustomItemRegistry customItems;
    readonly PluginCustomEffectRegistry customEffects;

    private static readonly Action<(Plugin Owner, string EventName), Exception> reportSubscriberError =
        static (context, error) => context.Owner.Log.Error($"{context.EventName} handler failed: {error}");

    private readonly Action<Exception> playerError;
    private readonly Action<Exception> damageError;
    private readonly Action<Exception> beforeRoleError;
    private readonly Action<Exception> connectionOpeningError;
    private readonly Action<Exception> beforeCustomEffectAppliedError;

    protected Plugin()
    {
        // Bind the virtual slot once without matching hidden methods or reflecting during delivery.
        Action<ItemPickedUpEvent> pickup = OnItemPickedUp;
        if (pickup.Method.DeclaringType != typeof(Plugin)) LegacyItemPickedUp = pickup;
        Action<ItemDroppedEvent> drop = OnItemDropped;
        if (drop.Method.DeclaringType != typeof(Plugin)) LegacyItemDropped = drop;
        Action<PlayerHealedEvent> healed = OnPlayerHealed;
        if (healed.Method.DeclaringType != typeof(Plugin)) LegacyPlayerHealed = healed;
        subscriptions = new(Defer);
        commands = new(action => TryPostToOwner(action));
        customItems = new(() => Id);
        customEffects = new(() => Id);
        subscriptions.DamageInterestChanged = () => DamageInterestChanged?.Invoke();
        playerError = error => Log.Error($"Player event handler failed: {error}");
        damageError = error => Log.Error($"BeforeDamage handler failed: {error}");
        beforeRoleError = error => Log.Error($"BeforeRoleChange handler failed: {error}");
        connectionOpeningError = error => Log.Error($"ConnectionOpening handler failed: {error}");
        beforeCustomEffectAppliedError = error => Log.Error($"BeforeCustomEffectApplied handler failed: {error}");
        InitializePublicContent();
    }

    /// <summary>Raised when damage subscription state changes (host interest publishing).</summary>
    internal event Action? DamageInterestChanged;

    internal bool HasDamageSubscribers => subscriptions.HasDamageSubscribers;

    internal bool HasBeforeRoleSubscribers => subscriptions.HasBeforeRoleSubscribers;

    internal bool HasDiedSubscribers => subscriptions.PlayerDiedChannel.HasSubscribers;
    internal bool HasHealedSubscribers => subscriptions.PlayerHealedChannel.HasSubscribers;
    internal bool HasEffectSubscribers => subscriptions.EffectStateChangedChannel.HasSubscribers;
    internal bool HasConnectionOpeningSubscribers => subscriptions.HasConnectionOpeningSubscribers;
    internal bool HasConnectionOpenedSubscribers => subscriptions.ConnectionOpenedChannel.HasSubscribers;
    internal bool HasConnectionClosedSubscribers => subscriptions.ConnectionClosedChannel.HasSubscribers;
    internal Action<ItemPickedUpEvent>? LegacyItemPickedUp { get; }
    internal Action<ItemDroppedEvent>? LegacyItemDropped { get; }
    internal Action<PlayerHealedEvent>? LegacyPlayerHealed { get; }
    internal Action<GeneratorStartedEvent>? LegacyGeneratorStarted { get; private set; }
    internal Action<GeneratorEngagedEvent>? LegacyGeneratorEngaged { get; private set; }
    internal Action<GeneratorUnlockedEvent>? LegacyGeneratorUnlocked { get; private set; }
    internal Action<GeneratorDoorToggledEvent>? LegacyGeneratorDoorToggled { get; private set; }
    internal Action<GeneratorActivationStoppedEvent>? LegacyGeneratorActivationStopped { get; private set; }

    // Called only during opted-in Greenfield generation activation; no hot-path reflection.
    internal Action<DoorInteractedEvent>? LegacyDoorInteracted { get; private set; }
    internal Action<ElevatorUsedEvent>? LegacyElevatorUsed { get; private set; }
    internal Action<LockerToggledEvent>? LegacyLockerToggled { get; private set; }

    internal Action<BeforeDamageEvent>? LegacyBeforeDamage { get; private set; }

    internal Action<ConnectionOpeningEvent>? LegacyConnectionOpening { get; private set; }

    internal void BindConnectionOpeningLegacy()
    {
        Action<ConnectionOpeningEvent> handler = OnConnectionOpening;
        if (handler.Method.DeclaringType != typeof(Plugin)) LegacyConnectionOpening = handler;
    }

    internal Action<BeforeCustomEffectAppliedEvent>? LegacyBeforeCustomEffectApplied { get; private set; }

    internal void BindBeforeCustomEffectLegacy()
    {
        Action<BeforeCustomEffectAppliedEvent> handler = OnBeforeCustomEffectApplied;
        if (handler.Method.DeclaringType != typeof(Plugin)) LegacyBeforeCustomEffectApplied = handler;
    }

    internal Action<RoleChangedEvent>? LegacyRoleChanged { get; private set; }
    internal Action<PlayerDiedEvent>? LegacyPlayerDied { get; private set; }

    internal void BindPlayerOutcomeLegacy()
    {
        Action<RoleChangedEvent> role = OnRoleChanged;
        if (role.Method.DeclaringType != typeof(Plugin)) LegacyRoleChanged = role;
        Action<PlayerDiedEvent> death = OnPlayerDied;
        if (death.Method.DeclaringType != typeof(Plugin)) LegacyPlayerDied = death;
    }

    internal void BindBeforeDamageLegacy()
    {
        Action<BeforeDamageEvent> handler = OnBeforeDamage;
        if (handler.Method.DeclaringType != typeof(Plugin)) LegacyBeforeDamage = handler;
    }

    internal Action<RoundStartedEvent>? LegacyRoundStarted { get; private set; }
    internal Action<RoundEndedEvent>? LegacyRoundEnded { get; private set; }
    internal Action<RoundRestartedEvent>? LegacyRoundRestarted { get; private set; }

    internal Action<PlayerEvent>? LegacyPlayerAdded { get; private set; }
    internal Action<PlayerEvent>? LegacyPlayerJoined { get; private set; }

    internal void BindArrivalLegacy()
    {
        Action<PlayerEvent> added = OnPlayerAdded;
        if (added.Method.DeclaringType != typeof(Plugin)) LegacyPlayerAdded = added;
        Action<PlayerEvent> joined = OnPlayerJoined;
        if (joined.Method.DeclaringType != typeof(Plugin)) LegacyPlayerJoined = joined;
    }

    internal void BindRoundLegacy()
    {
        Action<RoundStartedEvent> handler0 = OnRoundStarted;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyRoundStarted = handler0;
        Action<RoundEndedEvent> handler1 = OnRoundEnded;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyRoundEnded = handler1;
        Action<RoundRestartedEvent> handler2 = OnRoundRestarted;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyRoundRestarted = handler2;
    }

    internal Action<Scp914ActivatedEvent>? LegacyScp914Activated { get; private set; }
    internal Action<Scp914KnobChangedEvent>? LegacyScp914KnobChanged { get; private set; }
    internal Action<Scp914CycleCompletedEvent>? LegacyScp914CycleCompleted { get; private set; }

    internal Action<ItemUseStartedEvent>? LegacyItemUseStarted { get; private set; }
    internal Action<ItemUseActivatedEvent>? LegacyItemUseActivated { get; private set; }
    internal Action<ItemUseCancelledEvent>? LegacyItemUseCancelled { get; private set; }
    internal Action<ReloadStartedEvent>? LegacyReloadStarted { get; private set; }
    internal Action<ReloadCompletedEvent>? LegacyReloadCompleted { get; private set; }
    internal Action<ReloadCancelledEvent>? LegacyReloadCancelled { get; private set; }

    internal Action<PocketDimensionCapturedEvent>? LegacyPocketDimensionCaptured { get; private set; }
    internal Action<PocketDimensionEscapedEvent>? LegacyPocketDimensionEscaped { get; private set; }
    internal Action<PocketDimensionFailedEvent>? LegacyPocketDimensionFailed { get; private set; }

    internal void BindPocketPostLegacy()
    {
        Action<PocketDimensionCapturedEvent> handler0 = OnPocketDimensionCaptured;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyPocketDimensionCaptured = handler0;
        Action<PocketDimensionEscapedEvent> handler1 = OnPocketDimensionEscaped;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyPocketDimensionEscaped = handler1;
        Action<PocketDimensionFailedEvent> handler2 = OnPocketDimensionFailed;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyPocketDimensionFailed = handler2;
    }

    internal Action<ItemSelectedEvent>? LegacyItemSelected { get; private set; }
    internal Action<ItemRemovedEvent>? LegacyItemRemoved { get; private set; }
    internal Action<AttachmentChangedEvent>? LegacyAttachmentChanged { get; private set; }

    internal Action<ItemUseCompletedEvent>? LegacyItemUseCompleted { get; private set; }

    internal Action<CustomEffectAppliedEvent>? LegacyCustomEffectApplied { get; private set; }
    internal Action<CustomEffectRemovedEvent>? LegacyCustomEffectRemoved { get; private set; }

    internal void BindCustomEffectPostLegacy()
    {
        Action<CustomEffectAppliedEvent> handler0 = OnCustomEffectApplied;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyCustomEffectApplied = handler0;
        Action<CustomEffectRemovedEvent> handler1 = OnCustomEffectRemoved;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyCustomEffectRemoved = handler1;
    }

    internal void BindItemUseCompletedLegacy()
    {
        Action<ItemUseCompletedEvent> handler = OnItemUseCompleted;
        if (handler.Method.DeclaringType != typeof(Plugin)) LegacyItemUseCompleted = handler;
    }

    internal Action<WarheadStartedEvent>? LegacyWarheadStarted { get; private set; }
    internal Action<WarheadDetonatedEvent>? LegacyWarheadDetonated { get; private set; }
    internal Action<WarheadCancelledEvent>? LegacyWarheadCancelled { get; private set; }
    internal Action<WarheadLeverToggledEvent>? LegacyWarheadLeverToggled { get; private set; }
    internal Action<WarheadPanelUnlockedEvent>? LegacyWarheadPanelUnlocked { get; private set; }

    internal Action<IntercomUsageStartedEvent>? LegacyIntercomUsageStarted { get; private set; }
    internal Action<IntercomUsageEndedEvent>? LegacyIntercomUsageEnded { get; private set; }

    internal Action<PlayerHandcuffedEvent>? LegacyPlayerHandcuffed { get; private set; }
    internal Action<PlayerHandcuffsRemovedEvent>? LegacyPlayerHandcuffsRemoved { get; private set; }

    internal Action<ConnectionEvent>? LegacyConnectionOpened { get; private set; }
    internal Action<ConnectionEvent>? LegacyConnectionClosed { get; private set; }

    internal void BindConnectionStatePostLegacy()
    {
        Action<ConnectionEvent> opened = OnConnectionOpened;
        if (opened.Method.DeclaringType != typeof(Plugin)) LegacyConnectionOpened = opened;
        Action<ConnectionEvent> closed = OnConnectionClosed;
        if (closed.Method.DeclaringType != typeof(Plugin)) LegacyConnectionClosed = closed;
    }

    internal Action<EffectStateChangedEvent>? LegacyEffectStateChanged { get; private set; }

    internal void BindStockEffectStateLegacy()
    {
        Action<EffectStateChangedEvent> handler = OnEffectStateChanged;
        if (handler.Method.DeclaringType != typeof(Plugin)) LegacyEffectStateChanged = handler;
    }

    internal void BindHandcuffPostLegacy()
    {
        Action<PlayerHandcuffedEvent> handler0 = OnPlayerHandcuffed;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyPlayerHandcuffed = handler0;
        Action<PlayerHandcuffsRemovedEvent> handler1 = OnPlayerHandcuffsRemoved;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyPlayerHandcuffsRemoved = handler1;
    }

    internal void BindIntercomPostLegacy()
    {
        Action<IntercomUsageStartedEvent> handler0 = OnIntercomUsageStarted;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyIntercomUsageStarted = handler0;
        Action<IntercomUsageEndedEvent> handler1 = OnIntercomUsageEnded;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyIntercomUsageEnded = handler1;
    }

    internal void BindWarheadPostLegacy()
    {
        Action<WarheadStartedEvent> handler0 = OnWarheadStarted;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyWarheadStarted = handler0;
        Action<WarheadDetonatedEvent> handler1 = OnWarheadDetonated;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyWarheadDetonated = handler1;
        Action<WarheadCancelledEvent> handler2 = OnWarheadCancelled;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyWarheadCancelled = handler2;
        Action<WarheadLeverToggledEvent> handler3 = OnWarheadLeverToggled;
        if (handler3.Method.DeclaringType != typeof(Plugin)) LegacyWarheadLeverToggled = handler3;
        Action<WarheadPanelUnlockedEvent> handler4 = OnWarheadPanelUnlocked;
        if (handler4.Method.DeclaringType != typeof(Plugin)) LegacyWarheadPanelUnlocked = handler4;
    }

    internal void BindInventoryStatePostLegacy()
    {
        Action<ItemSelectedEvent> handler0 = OnItemSelected;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyItemSelected = handler0;
        Action<ItemRemovedEvent> handler1 = OnItemRemoved;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyItemRemoved = handler1;
        Action<AttachmentChangedEvent> handler2 = OnAttachmentChanged;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyAttachmentChanged = handler2;
    }

    internal void BindItemLifecyclePostLegacy()
    {
        Action<ItemUseStartedEvent> handler0 = OnItemUseStarted;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyItemUseStarted = handler0;
        Action<ItemUseActivatedEvent> handler1 = OnItemUseActivated;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyItemUseActivated = handler1;
        Action<ItemUseCancelledEvent> handler2 = OnItemUseCancelled;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyItemUseCancelled = handler2;
        Action<ReloadStartedEvent> handler3 = OnReloadStarted;
        if (handler3.Method.DeclaringType != typeof(Plugin)) LegacyReloadStarted = handler3;
        Action<ReloadCompletedEvent> handler4 = OnReloadCompleted;
        if (handler4.Method.DeclaringType != typeof(Plugin)) LegacyReloadCompleted = handler4;
        Action<ReloadCancelledEvent> handler5 = OnReloadCancelled;
        if (handler5.Method.DeclaringType != typeof(Plugin)) LegacyReloadCancelled = handler5;
    }

    internal void BindScp914PostLegacy()
    {
        Action<Scp914ActivatedEvent> handler0 = OnScp914Activated;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyScp914Activated = handler0;
        Action<Scp914KnobChangedEvent> handler1 = OnScp914KnobChanged;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyScp914KnobChanged = handler1;
        Action<Scp914CycleCompletedEvent> handler2 = OnScp914CycleCompleted;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyScp914CycleCompleted = handler2;
    }

    internal void BindFacilityLegacy()
    {
        Action<DoorInteractedEvent> handler0 = OnDoorInteracted;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyDoorInteracted = handler0;
        Action<ElevatorUsedEvent> handler1 = OnElevatorUsed;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyElevatorUsed = handler1;
        Action<LockerToggledEvent> handler2 = OnLockerToggled;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyLockerToggled = handler2;
    }

    internal void BindGeneratorLegacy()
    {
        Action<GeneratorStartedEvent> handler0 = OnGeneratorStarted;
        if (handler0.Method.DeclaringType != typeof(Plugin)) LegacyGeneratorStarted = handler0;
        Action<GeneratorEngagedEvent> handler1 = OnGeneratorEngaged;
        if (handler1.Method.DeclaringType != typeof(Plugin)) LegacyGeneratorEngaged = handler1;
        Action<GeneratorUnlockedEvent> handler2 = OnGeneratorUnlocked;
        if (handler2.Method.DeclaringType != typeof(Plugin)) LegacyGeneratorUnlocked = handler2;
        Action<GeneratorDoorToggledEvent> handler3 = OnGeneratorDoorToggled;
        if (handler3.Method.DeclaringType != typeof(Plugin)) LegacyGeneratorDoorToggled = handler3;
        Action<GeneratorActivationStoppedEvent> handler4 = OnGeneratorActivationStopped;
        if (handler4.Method.DeclaringType != typeof(Plugin)) LegacyGeneratorActivationStopped = handler4;
    }


    internal bool HasItemPickedUpSubscribers => subscriptions.ItemPickedUpChannel.HasSubscribers;
    internal bool HasItemDroppedSubscribers => subscriptions.ItemDroppedChannel.HasSubscribers;
    internal bool HasItemSelectedSubscribers => subscriptions.ItemSelectedChannel.HasSubscribers;
    internal bool HasItemRemovedSubscribers => subscriptions.ItemRemovedChannel.HasSubscribers;
    internal bool HasItemUseSubscribers => subscriptions.ItemUse.HasSubscribers;
    internal bool HasItemUseStartedSubscribers => subscriptions.ItemUse.StartedChannel.HasSubscribers;
    internal bool HasItemUseActivatedSubscribers => subscriptions.ItemUse.ActivatedChannel.HasSubscribers;
    internal bool HasItemUseCompletedSubscribers => subscriptions.ItemUse.CompletedChannel.HasSubscribers;
    internal bool HasItemUseCancelledSubscribers => subscriptions.ItemUse.CancelledChannel.HasSubscribers;
    internal bool HasShotFiredSubscribers => subscriptions.ShotFiredChannel.HasSubscribers;
    internal bool HasAttachmentChangedSubscribers => subscriptions.AttachmentChangedChannel.HasSubscribers;
    internal bool HasReloadSubscribers => subscriptions.Reload.HasSubscribers;
    internal bool HasReloadStartedSubscribers => subscriptions.Reload.StartedChannel.HasSubscribers;
    internal bool HasReloadCompletedSubscribers => subscriptions.Reload.CompletedChannel.HasSubscribers;
    internal bool HasReloadCancelledSubscribers => subscriptions.Reload.CancelledChannel.HasSubscribers;
    internal bool HasDoorInteractedSubscribers => subscriptions.DoorInteractedChannel.HasSubscribers;
    internal bool HasElevatorUsedSubscribers => subscriptions.ElevatorUsedChannel.HasSubscribers;
    internal bool HasLockerToggledSubscribers => subscriptions.LockerToggledChannel.HasSubscribers;
    internal bool HasRoundStartedSubscribers => subscriptions.RoundStartedChannel.HasSubscribers;
    internal bool HasWaitingForPlayersEnteredSubscribers => subscriptions.WaitingForPlayersEnteredChannel.HasSubscribers;
    internal bool HasRoundEndedSubscribers => subscriptions.RoundEndedChannel.HasSubscribers;
    internal bool HasWaveSpawnedSubscribers => subscriptions.WaveSpawnedChannel.HasSubscribers;
    internal bool HasWarheadSubscribers => subscriptions.HasWarheadSubscribers;
    internal bool HasWarheadStartedSubscribers => subscriptions.WarheadStartedChannel.HasSubscribers;
    internal bool HasWarheadDetonatedSubscribers => subscriptions.WarheadDetonatedChannel.HasSubscribers;
    internal bool HasAbilityUsedSubscribers => subscriptions.AbilityUsedChannel.HasSubscribers;
    internal bool HasGeneratorStartedSubscribers => subscriptions.GeneratorStartedChannel.HasSubscribers;
    internal bool HasGeneratorEngagedSubscribers => subscriptions.GeneratorEngagedChannel.HasSubscribers;
    internal bool HasTeslaShockedSubscribers => subscriptions.TeslaShockedChannel.HasSubscribers;
    internal bool HasDecontaminationPhaseChangedSubscribers => subscriptions.DecontaminationPhaseChangedChannel.HasSubscribers;
    internal bool HasPlayerEscapedSubscribers => subscriptions.PlayerEscapedChannel.HasSubscribers;
    internal bool HasPlayerTeleportedSubscribers => subscriptions.PlayerTeleportedChannel.HasSubscribers;
    internal bool HasAdminToyInteractedSubscribers => subscriptions.AdminToyInteractedChannel.HasSubscribers;
    internal bool HasAudioLogPlaybackStartedSubscribers => subscriptions.AudioLogPlaybackStartedChannel.HasSubscribers;
    internal bool HasLandlineUsedSubscribers => subscriptions.LandlineUsedChannel.HasSubscribers;
    internal bool HasPocketDimensionCapturedSubscribers => subscriptions.PocketDimensionCapturedChannel.HasSubscribers;
    internal bool HasPocketDimensionEscapedSubscribers => subscriptions.PocketDimensionEscapedChannel.HasSubscribers;
    internal bool HasPocketDimensionFailedSubscribers => subscriptions.PocketDimensionFailedChannel.HasSubscribers;
    internal bool HasIntercomUsageStartedSubscribers => subscriptions.IntercomUsageStartedChannel.HasSubscribers;
    internal bool HasIntercomUsageEndedSubscribers => subscriptions.IntercomUsageEndedChannel.HasSubscribers;
    internal bool HasScp914ActivatedSubscribers => subscriptions.Scp914ActivatedChannel.HasSubscribers;
    internal bool HasThrowableThrownSubscribers => subscriptions.ThrowableThrownChannel.HasSubscribers;
    internal bool HasWarheadCancelledSubscribers => subscriptions.WarheadCancelledChannel.HasSubscribers;
    internal bool HasPlayerHandcuffedSubscribers => subscriptions.PlayerHandcuffedChannel.HasSubscribers;
    internal bool HasPlayerHandcuffsRemovedSubscribers => subscriptions.PlayerHandcuffsRemovedChannel.HasSubscribers;
    internal bool HasCassieAnnouncementQueuedSubscribers => subscriptions.CassieAnnouncementQueuedChannel.HasSubscribers;
    internal bool HasSpectatingTargetChangedSubscribers => subscriptions.SpectatingTargetChangedChannel.HasSubscribers;
    internal bool HasRadioToggledSubscribers => subscriptions.RadioToggledChannel.HasSubscribers;
    internal bool HasWarheadLeverToggledSubscribers => subscriptions.WarheadLeverToggledChannel.HasSubscribers;
    internal bool HasGeneratorUnlockedSubscribers => subscriptions.GeneratorUnlockedChannel.HasSubscribers;
    internal bool HasGeneratorDoorToggledSubscribers => subscriptions.GeneratorDoorToggledChannel.HasSubscribers;
    internal bool HasGeneratorActivationStoppedSubscribers => subscriptions.GeneratorActivationStoppedChannel.HasSubscribers;
    internal bool HasVoiceChannelChangedSubscribers => subscriptions.VoiceChannelChangedChannel.HasSubscribers;
    internal bool HasMuteFlagsChangedSubscribers => subscriptions.MuteFlagsChangedChannel.HasSubscribers;
    internal bool HasRoundRestartRequestedSubscribers => subscriptions.RoundRestartRequestedChannel.HasSubscribers;
    internal bool HasRoundRestartedSubscribers => subscriptions.RoundRestartedChannel.HasSubscribers;
    internal bool HasScp914KnobChangedSubscribers => subscriptions.Scp914KnobChangedChannel.HasSubscribers;
    internal bool HasGrenadeExplodedSubscribers => subscriptions.GrenadeExplodedChannel.HasSubscribers;
    internal bool HasJailbirdAttackedSubscribers => subscriptions.JailbirdAttackedChannel.HasSubscribers;
    internal bool HasJailbirdExplodedSubscribers => subscriptions.JailbirdExplodedChannel.HasSubscribers;
    internal bool HasScp914CycleCompletedSubscribers => subscriptions.Scp914CycleCompletedChannel.HasSubscribers;
    internal bool HasWarheadPanelUnlockedSubscribers => subscriptions.WarheadPanelUnlockedChannel.HasSubscribers;
    internal bool HasVoiceStartedTransmittingSubscribers => subscriptions.VoiceStartedTransmittingChannel.HasSubscribers;
    internal bool HasDryFiredSubscribers => subscriptions.DryFiredChannel.HasSubscribers;
    internal bool HasMicroHidExplodedSubscribers => subscriptions.MicroHidExplodedChannel.HasSubscribers;
    internal bool HasMicroHidWindDownSubscribers => subscriptions.MicroHidWindDownChannel.HasSubscribers;
    internal bool HasBeforeCustomEffectAppliedSubscribers => subscriptions.HasBeforeCustomEffectAppliedSubscribers;
    internal bool HasCustomEffectAppliedSubscribers => subscriptions.CustomEffectAppliedChannel.HasSubscribers;
    internal bool HasCustomEffectRemovedSubscribers => subscriptions.CustomEffectRemovedChannel.HasSubscribers;
    internal bool HasCustomEffectTickedSubscribers => subscriptions.CustomEffectTickedChannel.HasSubscribers;

    private void DispatchSubscribers<T>(EventChannel<T> channel, T value, string eventName) =>
        channel.Dispatch(value, (this, eventName), reportSubscriberError);

    internal void DispatchDiedTyped(PlayerDiedEvent value) =>
        DispatchSubscribers(subscriptions.PlayerDiedChannel, value, "PlayerDied");

    internal void DispatchHealedTyped(PlayerHealedEvent value) =>
        DispatchSubscribers(subscriptions.PlayerHealedChannel, value, "PlayerHealed");

    internal void DispatchEffectTyped(EffectStateChangedEvent value) =>
        DispatchSubscribers(subscriptions.EffectStateChangedChannel, value, "EffectStateChanged");

    internal void DispatchBeforeRoleChangeTyped(BeforeRoleChangeEvent value) =>
        subscriptions.DispatchBeforeRoleChange(value, beforeRoleError);

    internal void DispatchDamageTyped(BeforeDamageEvent value) =>
        subscriptions.DispatchDamage(value, damageError);

    internal void DispatchConnectionOpeningTyped(ConnectionOpeningEvent value) =>
        subscriptions.DispatchConnectionOpening(value, connectionOpeningError);

    internal void DispatchConnectionOpenedTyped(ConnectionEvent value) =>
        DispatchSubscribers(subscriptions.ConnectionOpenedChannel, value, "ConnectionOpened");

    internal void DispatchConnectionClosedTyped(ConnectionEvent value) =>
        DispatchSubscribers(subscriptions.ConnectionClosedChannel, value, "ConnectionClosed");

    // Keep host-specific override admission at the call site; only dispatch order is shared.
    internal void DispatchItemPickedUpCompat(ItemPickedUpEvent value, bool includeLegacy)
    {
        DispatchItemPickedUpTyped(value);
        if (includeLegacy) OnItemPickedUp(value);
    }

    internal void DispatchItemPickedUpTyped(ItemPickedUpEvent value) =>
        DispatchSubscribers(subscriptions.ItemPickedUpChannel, value, "ItemPickedUp");

    // Keep host-specific override admission at the call site; only dispatch order is shared.
    internal void DispatchItemDroppedCompat(ItemDroppedEvent value, bool includeLegacy)
    {
        DispatchItemDroppedTyped(value);
        if (includeLegacy) OnItemDropped(value);
    }

    internal void DispatchItemDroppedTyped(ItemDroppedEvent value) =>
        DispatchSubscribers(subscriptions.ItemDroppedChannel, value, "ItemDropped");

    internal void DispatchItemSelectedTyped(ItemSelectedEvent value) =>
        DispatchSubscribers(subscriptions.ItemSelectedChannel, value, "ItemSelected");

    internal void DispatchItemRemovedTyped(ItemRemovedEvent value) =>
        DispatchSubscribers(subscriptions.ItemRemovedChannel, value, "ItemRemoved");

    internal void DispatchItemUseStartedTyped(ItemUseStartedEvent value) =>
        DispatchSubscribers(subscriptions.ItemUse.StartedChannel, value, "ItemUseStarted");

    internal void DispatchItemUseActivatedTyped(ItemUseActivatedEvent value) =>
        DispatchSubscribers(subscriptions.ItemUse.ActivatedChannel, value, "ItemUseActivated");

    internal void DispatchItemUseCompletedTyped(ItemUseCompletedEvent value) =>
        DispatchSubscribers(subscriptions.ItemUse.CompletedChannel, value, "ItemUseCompleted");

    internal void DispatchItemUseCancelledTyped(ItemUseCancelledEvent value) =>
        DispatchSubscribers(subscriptions.ItemUse.CancelledChannel, value, "ItemUseCancelled");

    internal void DispatchShotFiredTyped(ShotFiredEvent value) =>
        DispatchSubscribers(subscriptions.ShotFiredChannel, value, "ShotFired");

    internal void DispatchAttachmentChangedTyped(AttachmentChangedEvent value) =>
        DispatchSubscribers(subscriptions.AttachmentChangedChannel, value, "AttachmentChanged");

    internal void DispatchReloadStartedTyped(ReloadStartedEvent value) =>
        DispatchSubscribers(subscriptions.Reload.StartedChannel, value, "ReloadStarted");

    internal void DispatchReloadCompletedTyped(ReloadCompletedEvent value) =>
        DispatchSubscribers(subscriptions.Reload.CompletedChannel, value, "ReloadCompleted");

    internal void DispatchReloadCancelledTyped(ReloadCancelledEvent value) =>
        DispatchSubscribers(subscriptions.Reload.CancelledChannel, value, "ReloadCancelled");

    internal void DispatchDoorInteractedTyped(DoorInteractedEvent value) =>
        DispatchSubscribers(subscriptions.DoorInteractedChannel, value, "DoorInteracted");

    internal void DispatchElevatorUsedTyped(ElevatorUsedEvent value) =>
        DispatchSubscribers(subscriptions.ElevatorUsedChannel, value, "ElevatorUsed");

    internal void DispatchLockerToggledTyped(LockerToggledEvent value) =>
        DispatchSubscribers(subscriptions.LockerToggledChannel, value, "LockerToggled");

    internal void DispatchRoundStartedTyped(RoundStartedEvent value) =>
        DispatchSubscribers(subscriptions.RoundStartedChannel, value, "RoundStarted");
    internal void DispatchWaitingForPlayersEnteredTyped(WaitingForPlayersEnteredEvent value) =>
        DispatchSubscribers(subscriptions.WaitingForPlayersEnteredChannel, value, "WaitingForPlayersEntered");

    internal void DispatchRoundEndedTyped(RoundEndedEvent value) =>
        DispatchSubscribers(subscriptions.RoundEndedChannel, value, "RoundEnded");

    internal void DispatchWaveSpawnedTyped(WaveSpawnedEvent value) =>
        DispatchSubscribers(subscriptions.WaveSpawnedChannel, value, "WaveSpawned");

    internal void DispatchWarheadStartedTyped(WarheadStartedEvent value) =>
        DispatchSubscribers(subscriptions.WarheadStartedChannel, value, "WarheadStarted");

    internal void DispatchWarheadDetonatedTyped(WarheadDetonatedEvent value) =>
        DispatchSubscribers(subscriptions.WarheadDetonatedChannel, value, "WarheadDetonated");

    internal void DispatchAbilityUsedTyped(AbilityUsedEvent value) =>
        DispatchSubscribers(subscriptions.AbilityUsedChannel, value, "AbilityUsed");

    internal void DispatchGeneratorStartedTyped(GeneratorStartedEvent value) =>
        DispatchSubscribers(subscriptions.GeneratorStartedChannel, value, "GeneratorStarted");

    internal void DispatchGeneratorEngagedTyped(GeneratorEngagedEvent value) =>
        DispatchSubscribers(subscriptions.GeneratorEngagedChannel, value, "GeneratorEngaged");

    internal void DispatchTeslaShockedTyped(TeslaShockedEvent value) =>
        DispatchSubscribers(subscriptions.TeslaShockedChannel, value, "TeslaShocked");

    internal void DispatchDecontaminationPhaseChangedTyped(DecontaminationPhaseChangedEvent value) =>
        DispatchSubscribers(subscriptions.DecontaminationPhaseChangedChannel, value, "DecontaminationPhaseChanged");

    internal void DispatchPlayerEscapedTyped(PlayerEscapedEvent value) =>
        DispatchSubscribers(subscriptions.PlayerEscapedChannel, value, "PlayerEscaped");
    internal void DispatchPlayerTeleportedTyped(PlayerTeleportedEvent value) =>
        DispatchSubscribers(subscriptions.PlayerTeleportedChannel, value, "PlayerTeleported");
    internal void DispatchAdminToyInteractedTyped(AdminToyInteractedEvent value) =>
        DispatchSubscribers(subscriptions.AdminToyInteractedChannel, value, "AdminToyInteracted");
    internal void DispatchAudioLogPlaybackStartedTyped(AudioLogPlaybackStartedEvent value) =>
        DispatchSubscribers(subscriptions.AudioLogPlaybackStartedChannel, value, "AudioLogPlaybackStarted");

    internal void DispatchLandlineUsedTyped(LandlineUsedEvent value) =>
        DispatchSubscribers(subscriptions.LandlineUsedChannel, value, "LandlineUsed");
    internal void DispatchPocketDimensionCapturedTyped(PocketDimensionCapturedEvent value) =>
        DispatchSubscribers(subscriptions.PocketDimensionCapturedChannel, value, "PocketDimensionCaptured");
    internal void DispatchPocketDimensionEscapedTyped(PocketDimensionEscapedEvent value) =>
        DispatchSubscribers(subscriptions.PocketDimensionEscapedChannel, value, "PocketDimensionEscaped");
    internal void DispatchPocketDimensionFailedTyped(PocketDimensionFailedEvent value) =>
        DispatchSubscribers(subscriptions.PocketDimensionFailedChannel, value, "PocketDimensionFailed");
    internal void DispatchIntercomUsageStartedTyped(IntercomUsageStartedEvent value) =>
        DispatchSubscribers(subscriptions.IntercomUsageStartedChannel, value, "IntercomUsageStarted");
    internal void DispatchIntercomUsageEndedTyped(IntercomUsageEndedEvent value) =>
        DispatchSubscribers(subscriptions.IntercomUsageEndedChannel, value, "IntercomUsageEnded");
    internal void DispatchScp914ActivatedTyped(Scp914ActivatedEvent value) =>
        DispatchSubscribers(subscriptions.Scp914ActivatedChannel, value, "Scp914Activated");
    internal void DispatchThrowableThrownTyped(ThrowableThrownEvent value) =>
        DispatchSubscribers(subscriptions.ThrowableThrownChannel, value, "ThrowableThrown");
    internal void DispatchWarheadCancelledTyped(WarheadCancelledEvent value) =>
        DispatchSubscribers(subscriptions.WarheadCancelledChannel, value, "WarheadCancelled");

    internal void DispatchPlayerHandcuffedTyped(PlayerHandcuffedEvent value) =>
        DispatchSubscribers(subscriptions.PlayerHandcuffedChannel, value, "PlayerHandcuffed");
    internal void DispatchPlayerHandcuffsRemovedTyped(PlayerHandcuffsRemovedEvent value) =>
        DispatchSubscribers(subscriptions.PlayerHandcuffsRemovedChannel, value, "PlayerHandcuffsRemoved");
    internal void DispatchCassieAnnouncementQueuedTyped(CassieAnnouncementQueuedEvent value) =>
        DispatchSubscribers(subscriptions.CassieAnnouncementQueuedChannel, value, "CassieAnnouncementQueued");
    internal void DispatchSpectatingTargetChangedTyped(SpectatingTargetChangedEvent value) =>
        DispatchSubscribers(subscriptions.SpectatingTargetChangedChannel, value, "SpectatingTargetChanged");
    internal void DispatchRadioToggledTyped(RadioToggledEvent value) =>
        DispatchSubscribers(subscriptions.RadioToggledChannel, value, "RadioToggled");
    internal void DispatchWarheadLeverToggledTyped(WarheadLeverToggledEvent value) =>
        DispatchSubscribers(subscriptions.WarheadLeverToggledChannel, value, "WarheadLeverToggled");
    internal void DispatchGeneratorUnlockedTyped(GeneratorUnlockedEvent value) =>
        DispatchSubscribers(subscriptions.GeneratorUnlockedChannel, value, "GeneratorUnlocked");
    internal void DispatchGeneratorDoorToggledTyped(GeneratorDoorToggledEvent value) =>
        DispatchSubscribers(subscriptions.GeneratorDoorToggledChannel, value, "GeneratorDoorToggled");
    internal void DispatchGeneratorActivationStoppedTyped(GeneratorActivationStoppedEvent value) =>
        DispatchSubscribers(subscriptions.GeneratorActivationStoppedChannel, value, "GeneratorActivationStopped");

    internal void DispatchVoiceChannelChangedTyped(VoiceChannelChangedEvent value) =>
        DispatchSubscribers(subscriptions.VoiceChannelChangedChannel, value, "VoiceChannelChanged");
    internal void DispatchMuteFlagsChangedTyped(MuteFlagsChangedEvent value) =>
        DispatchSubscribers(subscriptions.MuteFlagsChangedChannel, value, "MuteFlagsChanged");
    internal void DispatchRoundRestartRequestedTyped(RoundRestartRequestedEvent value) =>
        DispatchSubscribers(subscriptions.RoundRestartRequestedChannel, value, "RoundRestartRequested");
    internal void DispatchRoundRestartedTyped(RoundRestartedEvent value) =>
        DispatchSubscribers(subscriptions.RoundRestartedChannel, value, "RoundRestarted");
    internal void DispatchScp914KnobChangedTyped(Scp914KnobChangedEvent value) =>
        DispatchSubscribers(subscriptions.Scp914KnobChangedChannel, value, "Scp914KnobChanged");
    internal void DispatchGrenadeExplodedTyped(GrenadeExplodedEvent value) =>
        DispatchSubscribers(subscriptions.GrenadeExplodedChannel, value, "GrenadeExploded");

    internal void DispatchJailbirdAttackedTyped(JailbirdAttackedEvent value) =>
        DispatchSubscribers(subscriptions.JailbirdAttackedChannel, value, "JailbirdAttacked");
    internal void DispatchJailbirdExplodedTyped(JailbirdExplodedEvent value) =>
        DispatchSubscribers(subscriptions.JailbirdExplodedChannel, value, "JailbirdExploded");
    internal void DispatchScp914CycleCompletedTyped(Scp914CycleCompletedEvent value) =>
        DispatchSubscribers(subscriptions.Scp914CycleCompletedChannel, value, "Scp914CycleCompleted");
    internal void DispatchWarheadPanelUnlockedTyped(WarheadPanelUnlockedEvent value) =>
        DispatchSubscribers(subscriptions.WarheadPanelUnlockedChannel, value, "WarheadPanelUnlocked");
    internal void DispatchVoiceStartedTransmittingTyped(VoiceStartedTransmittingEvent value) =>
        DispatchSubscribers(subscriptions.VoiceStartedTransmittingChannel, value, "VoiceStartedTransmitting");

    internal void DispatchDryFiredTyped(DryFiredEvent value) =>
        DispatchSubscribers(subscriptions.DryFiredChannel, value, "DryFired");
    internal void DispatchMicroHidExplodedTyped(MicroHidExplodedEvent value) =>
        DispatchSubscribers(subscriptions.MicroHidExplodedChannel, value, "MicroHidExploded");
    internal void DispatchMicroHidWindDownTyped(MicroHidWindDownEvent value) =>
        DispatchSubscribers(subscriptions.MicroHidWindDownChannel, value, "MicroHidWindDown");

    internal void DispatchBeforeCustomEffectAppliedTyped(BeforeCustomEffectAppliedEvent value) =>
        subscriptions.DispatchBeforeCustomEffectApplied(value, beforeCustomEffectAppliedError);
    internal void DispatchCustomEffectAppliedTyped(CustomEffectAppliedEvent value) =>
        DispatchSubscribers(subscriptions.CustomEffectAppliedChannel, value, "CustomEffectApplied");
    internal void DispatchCustomEffectRemovedTyped(CustomEffectRemovedEvent value) =>
        DispatchSubscribers(subscriptions.CustomEffectRemovedChannel, value, "CustomEffectRemoved");
    internal bool HasScp914OutcomeSubscribers => subscriptions.Scp914ItemOutcomeChannel.HasSubscribers;

    internal void DispatchScp914OutcomeTyped(Scp914ItemOutcomeEvent value) =>
        DispatchSubscribers(subscriptions.Scp914ItemOutcomeChannel, value, "Scp914ItemOutcome");

    internal bool HasFirearmAdsSubscribers => subscriptions.FirearmAdsChangedChannel.HasSubscribers;

    internal void DispatchFirearmAdsChangedTyped(FirearmAdsChangedEvent value) =>
        DispatchSubscribers(subscriptions.FirearmAdsChangedChannel, value, "FirearmAdsChanged");

    internal bool HasScp049ResurrectionSubscribers => subscriptions.Scp049ResurrectionCompletedChannel.HasSubscribers;

    internal void DispatchScp049ResurrectionTyped(Scp049ResurrectionCompletedEvent value) =>
        DispatchSubscribers(subscriptions.Scp049ResurrectionCompletedChannel, value, "Scp049ResurrectionCompleted");

    internal void DispatchCustomEffectTickedTyped(CustomEffectTickedEvent value) =>
        DispatchSubscribers(subscriptions.CustomEffectTickedChannel, value, "CustomEffectTicked");

    IModuleContext? context;

    /// <summary>Scoped services, events and commands. Available after the host loads the plugin;
    /// accessing it before activation throws instead of returning null.</summary>
    public IModuleContext Context => context
        ?? throw new InvalidOperationException("Plugin is not activated yet; Context is assigned by the host before OnEnabled");

    internal void Attach(IModuleContext value) => context = value;

    readonly CancellationTokenSource lifetime = new();

    /// <summary>Cancelled when this generation unloads (before <see cref="OnDisabled"/> runs).
    /// Link it into your own timers/tasks instead of managing a private token source.</summary>
    public CancellationToken LifetimeToken => lifetime.Token;

    internal void CancelLifetime()
    {
        try { lifetime.Cancel(); }
        catch (ObjectDisposedException) { }
        catch (AggregateException ex)
        {
            // A plugin callback must not short-circuit generation cleanup.
            Console.Error.WriteLine($"SLForge {Id}: {ex.InnerExceptions.Count} lifetime callback(s) failed");
        }
    }
    /// <summary>The scoped configuration folder when loaded from a server installation.</summary>
    public string? ConfigurationDirectory { get; internal set; }
    /// <summary>The scoped data folder when loaded from a server installation.</summary>
    public string? DataDirectory { get; internal set; }

    /// <summary>Manifest plugin ID assigned by the host at load; empty before activation.</summary>
    public string Id { get; internal set; } = string.Empty;
    /// <summary>Display name. Defaults to the entry assembly name.</summary>
    public virtual string Name => GetType().Assembly.GetName().Name ?? GetType().Name;
    /// <summary>Short plugin description. Override to provide one.</summary>
    public virtual string Description => string.Empty;
    /// <summary>Plugin author from the entry assembly company attribute, if any.</summary>
    public virtual string Author =>
        GetType().Assembly.GetCustomAttribute<AssemblyCompanyAttribute>()?.Company ?? string.Empty;
    /// <summary>Entry assembly version.</summary>
    public virtual Version Version => GetType().Assembly.GetName().Version ?? new Version(0, 0, 0);

    PluginLogger? log;

    /// <summary>Scoped logger prefixed with this plugin's ID.</summary>
    public PluginLogger Log => log ??= new(() => string.IsNullOrEmpty(Id) ? GetType().Name : Id);

    /// <summary>Typed subscriptions bound to this instance/generation. See <see cref="IPluginEvents"/>.</summary>
    public IPluginEvents Events => subscriptions;

    internal bool HasSubscribers<T>(PluginNotification<T> notification) =>
        subscriptions.FindNotificationChannel(notification)?.HasSubscribers == true;

    internal void PublishNotification<T>(PluginNotification<T> notification, T value)
    {
        if (subscriptions.FindNotificationChannel(notification) is { } channel)
        {
            DispatchSubscribers(channel, value, notification.DiagnosticName);
        }
    }

    /// <summary>Plugin commands bound to this instance/generation. See <see cref="IPluginCommands"/>.</summary>
    public IPluginCommands Commands => commands;

    /// <summary>Custom item types bound to this instance/generation. See <see cref="IPluginCustomItems"/>.</summary>
    public IPluginCustomItems CustomItems => customItems;

    /// <summary>Custom effect types bound to this instance/generation. See <see cref="IPluginCustomEffects"/>.</summary>
    public IPluginCustomEffects CustomEffects => customEffects;

    internal bool TryDispatchCommand(PluginCommandContext context, out string? response) =>
        DispatchCommand(context, null, out response);

    internal bool TryDispatchClaimedCommand(PluginCommandContext context, long claim, out string? response) =>
        DispatchCommand(context, claim, out response);

    private bool DispatchCommand(PluginCommandContext context, long? claim, out string? response)
    {
        try
        {
            return commands.TryDispatch(context, claim, out response);
        }
        catch (Exception error)
        {
            Log.Error($"Command '{context.Name}' handler failed: {error}");
            response = $"Command '{context.Name}' failed.";
            return true;
        }
    }

    internal bool TryGetCommandPermission(string name, out string? permission) =>
        commands.TryGetPermission(name, out permission);

    internal bool TryGetCommandClaim(string name, out long claim, out string? permission) =>
        commands.TryGetClaim(name, out claim, out permission);

    internal string[] CommandNames => commands.PrimaryNames();

    internal void ClearCommandRegistrations() => commands.Clear();

    internal int ClearCustomItemRegistrations() => customItems.Clear();

    internal int ClearCustomEffectRegistrations() => customEffects.Clear();

    internal bool HasRoleChangedSubscribers => subscriptions.RoleChangedChannel.HasSubscribers;

    internal bool HasPlayerSubscribers(int kind) => subscriptions.HasPlayerSubscribers(kind);

    internal void DispatchPlayerTyped(int kind, PlayerEvent value) =>
        subscriptions.DispatchPlayer(kind, value, playerError);

    internal void DispatchRoleChangedTyped(RoleChangedEvent value) =>
        DispatchSubscribers(subscriptions.RoleChangedChannel, value, "RoleChanged");

    partial void InitializePublicContent();
    partial void ClearPublicContent();

    internal void ClearEventSubscriptions()
    {
        subscriptions.Clear();
        ClearPublicContent();
    }

    /// <summary>Schedules a one-shot callback for the next safe owner-command phase, after
    /// enable. Not inline. Admission failures throw; callback failures are logged. Work for
    /// an unloaded generation is discarded. Register custom types here before granting them.</summary>
    protected void OnServerReady(Action action) => Defer(action);

    internal void Defer(Action action) => OwnerWork.Post(action);

    /// <summary>Reads settings.json, writing the supplied defaults only on first use.</summary>
    protected T LoadOrCreateConfig<T>(T defaults) where T : class
    {
        var directory = ConfigurationDirectory
            ?? throw new InvalidOperationException("This host did not provide a configuration directory");
        var file = Path.Combine(directory, "settings.json");
        if (!File.Exists(file))
            WriteSettingsFile(file, defaults);
        return JsonSerializer.Deserialize<T>(File.ReadAllText(file))
            ?? throw new InvalidDataException($"Invalid plugin settings: {file}");
    }

    /// <summary>Writes the given value as settings.json in the configuration folder.</summary>
    protected void SaveConfigFile<T>(T value) where T : class
    {
        var directory = ConfigurationDirectory
            ?? throw new InvalidOperationException("This host did not provide a configuration directory");
        WriteSettingsFile(Path.Combine(directory, "settings.json"), value);
    }

    static void WriteSettingsFile(string file, object value)
    {
        var directory = Path.GetDirectoryName(file)!;
        Directory.CreateDirectory(directory);
        var temporary = Path.Combine(directory, $".settings-{Guid.NewGuid():N}.tmp");
        try
        {
            using (var stream = new FileStream(temporary, FileMode.CreateNew))
                JsonSerializer.Serialize(stream, value, new JsonSerializerOptions { WriteIndented = true });
            File.Move(temporary, file, overwrite: true);
        }
        finally { File.Delete(temporary); }
    }

    internal OwnerQueue OwnerWork { get; } = new();

    /// <summary>Queue a synchronous callback for the next available owner-command phase.
    /// Do not block the server thread waiting for this task.
    /// Background workers may call this; all live SDK operations belong inside action.
    /// A stopped generation rejects further work. Queue capacity is bounded;
    /// exceptions are logged by the host and fault the returned task.</summary>
    protected Task RunOnServerAsync(Action action, CancellationToken cancellation = default)
        => OwnerWork.Enqueue(action, cancellation);

    /// <summary>
    /// Starts asynchronous work whose first segment runs on the owner thread.
    /// Continuations after incomplete awaits run on the thread pool Р В Р вЂ Р В РІР‚С™Р Р†Р вЂљРЎСљ post back
    /// through this method (or <see cref="TryPostToOwner"/>) before touching live
    /// game state again. Prefer <c>ConfigureAwait(false)</c> inside such work.
    /// Never block on the returned task from the owner thread: it needs a later drain.
    /// </summary>
    protected Task RunOnServerAsync(Func<Task> work, CancellationToken cancellation = default)
    {
        ArgumentNullException.ThrowIfNull(work);
        if (MedkitStartPolicyPhase.IsActive) return Task.FromException(MedkitStartPolicyPhase.OwnerWorkRejected());
        var completion = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        // Unload cancels the returned task even if the work itself never finishes.
        var lifetimeRegistration = LifetimeToken.Register(() => completion.TrySetCanceled(LifetimeToken));
        _ = completion.Task.ContinueWith(_ => lifetimeRegistration.Dispose(), CancellationToken.None, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        var queued = OwnerWork.Enqueue(() =>
        {
            Task task;
            try { task = work() ?? Task.CompletedTask; }
            catch (Exception error) { completion.TrySetException(error); return; }
            _ = task.ContinueWith(t =>
            {
                if (t.IsCanceled) completion.TrySetCanceled();
                else if (t.IsFaulted) completion.TrySetException(t.Exception!.InnerExceptions);
                else completion.TrySetResult();
            }, CancellationToken.None, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        }, cancellation);
        _ = queued.ContinueWith(t =>
        {
            if (t.IsCanceled) completion.TrySetCanceled();
            else if (t.IsFaulted) completion.TrySetException(t.Exception!.InnerExceptions);
        }, CancellationToken.None, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
        return completion.Task;
    }

    /// <summary>Fire-and-forget owner callback: false when the generation stopped or
    /// the queue is full (logged). Exceptions inside the action are logged by the host.</summary>
    protected bool TryPostToOwner(Action action, CancellationToken cancellation = default)
    {
        ArgumentNullException.ThrowIfNull(action);
        var task = OwnerWork.Enqueue(action, cancellation);
        if (task.IsFaulted)
        {
            Log.Warn($"Owner queue rejected work: {task.Exception?.GetBaseException().Message}");
            return false;
        }
        return !task.IsCanceled;
    }

    /// <summary>
    /// Runs <paramref name="action"/> on the owner thread after <paramref name="period"/>,
    /// then waits a full period again after each callback completes. Positive
    /// periods shorter than one millisecond use one millisecond. Slow owner
    /// drains do not accumulate callbacks from one timer. Dispose the returned
    /// token to skip pending callbacks. Unload also cancels it. A callback that
    /// has already begun may finish.
    /// </summary>
    protected IDisposable RunEvery(TimeSpan period, Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        if (period <= TimeSpan.Zero) throw new ArgumentOutOfRangeException(nameof(period));
        return new OwnerSchedule(OwnerWork, LifetimeToken, Log, period, action, repeat: true);
    }

    /// <summary>
    /// Runs <paramref name="action"/> once after <paramref name="delay"/> on the
    /// owner thread. Disposing the token or unloading the plugin cancels it even
    /// if queued but not yet running. A callback that has begun may finish.
    /// </summary>
    protected IDisposable RunOnce(TimeSpan delay, Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        if (delay < TimeSpan.Zero) throw new ArgumentOutOfRangeException(nameof(delay));
        return new OwnerSchedule(OwnerWork, LifetimeToken, Log, delay, action, repeat: false);
    }

    /// <summary>Registers this generation's handlers and starts the plugin's work.</summary>
    public abstract void OnEnabled();

    /// <summary>Releases resources owned by the plugin. The host cancels the lifetime before this hook
    /// and clears SDK subscriptions during retirement even when this hook is not overridden.</summary>
    public virtual void OnDisabled()
    {
    }

    /// <summary>A Mirror connection is about to be registered. Cancelling rejects it.</summary>
    public virtual void OnConnectionOpening(ConnectionOpeningEvent connection) { }
    /// <summary>A Mirror connection was registered. Runs after this plugin's typed subscribers.</summary>
    public virtual void OnConnectionOpened(ConnectionEvent connection) { }
    /// <summary>A registered Mirror connection was removed. Runs after this plugin's typed subscribers.</summary>
    public virtual void OnConnectionClosed(ConnectionEvent connection) { }
    /// <summary>A player was added, possibly before authentication. IDs are not durable handles.
    /// Runs after this plugin's typed <see cref="IPluginEvents.PlayerAdded"/> handlers.</summary>
    public virtual void OnPlayerAdded(PlayerEvent player) { }
    /// <summary>Called after authentication online, or player creation in offline mode.
    /// Runs after this plugin's typed <see cref="IPluginEvents.PlayerJoined"/> handlers.</summary>
    public virtual void OnPlayerJoined(PlayerEvent player) { }
    /// <summary>A previously added real player is about to be removed.
    /// Runs after this plugin's typed <see cref="IPluginEvents.PlayerLeaving"/> handlers.</summary>
    public virtual void OnPlayerLeaving(PlayerEvent player) { }
    /// <summary>Role assignment finished. Copied identity only; live Game API is unavailable in dispatch.
    /// Runs after this plugin's typed <see cref="IPluginEvents.RoleChanged"/> handlers.</summary>
    public virtual void OnRoleChanged(RoleChangedEvent role) { }
    /// <summary>Runs synchronously before the Rust damage pipeline commits.
    /// Runs after this plugin's typed <see cref="IPluginEvents.BeforeDamage"/> handlers.</summary>
    public virtual void OnBeforeDamage(BeforeDamageEvent damage) { }
    /// <summary>Runs before a role assignment commits; mutate or cancel via the args.
    /// Runs after this plugin's typed <see cref="IPluginEvents.BeforeRoleChange"/> handlers.</summary>
    public virtual void OnBeforeRoleChange(BeforeRoleChangeEvent change) { }
    /// <summary>A player died (after-only). Runs after this plugin's typed <see cref="IPluginEvents.PlayerDied"/> handlers.</summary>
    public virtual void OnPlayerDied(PlayerDiedEvent died) { }
    /// <summary>Health increased through the central health setter (after-only).
    /// Runs after this plugin's typed <see cref="IPluginEvents.PlayerHealed"/> handlers.</summary>
    public virtual void OnPlayerHealed(PlayerHealedEvent healed) { }
    /// <summary>An effect intensity changed in the effects store (after-only).
    /// Runs after this plugin's typed <see cref="IPluginEvents.EffectStateChanged"/> handlers.</summary>
    public virtual void OnEffectStateChanged(EffectStateChangedEvent changed) { }
    /// <summary>A pickup transfer completed (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemPickedUp(ItemPickedUpEvent pickedUp) { }
    /// <summary>An item left the inventory as a ground pickup (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemDropped(ItemDroppedEvent dropped) { }
    /// <summary>The held item changed (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemSelected(ItemSelectedEvent selected) { }
    /// <summary>An item was destroyed without a pickup (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemRemoved(ItemRemovedEvent removed) { }
    /// <summary>A usable item's use started (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemUseStarted(ItemUseStartedEvent started) { }
    /// <summary>A usable item activated (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemUseActivated(ItemUseActivatedEvent activated) { }
    /// <summary>A usable item's use completed (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemUseCompleted(ItemUseCompletedEvent completed) { }
    /// <summary>A usable item's use was cancelled (after-only). Runs after typed handlers.</summary>
    public virtual void OnItemUseCancelled(ItemUseCancelledEvent cancelled) { }
    /// <summary>A firearm shot committed (after-only). Runs after typed handlers.</summary>
    public virtual void OnShotFired(ShotFiredEvent shotFired) { }
    /// <summary>A firearm's attachment code changed (after-only). Runs after typed handlers.</summary>
    public virtual void OnAttachmentChanged(AttachmentChangedEvent attachmentChanged) { }
    /// <summary>A firearm reload/unload started (after-only). Runs after typed handlers.</summary>
    public virtual void OnReloadStarted(ReloadStartedEvent reloadStarted) { }
    /// <summary>A firearm reload/unload completed (after-only). Runs after typed handlers.</summary>
    public virtual void OnReloadCompleted(ReloadCompletedEvent reloadCompleted) { }
    /// <summary>A firearm reload/unload was cancelled (after-only). Runs after typed handlers.</summary>
    public virtual void OnReloadCancelled(ReloadCancelledEvent reloadCancelled) { }
    /// <summary>A door interaction toggled the door (after-only). Runs after typed handlers.</summary>
    public virtual void OnDoorInteracted(DoorInteractedEvent doorInteracted) { }
    /// <summary>An elevator was used successfully (after-only). Runs after typed handlers.</summary>
    public virtual void OnElevatorUsed(ElevatorUsedEvent elevatorUsed) { }
    /// <summary>A locker chamber toggled (after-only). Runs after typed handlers.</summary>
    public virtual void OnLockerToggled(LockerToggledEvent lockerToggled) { }
    /// <summary>A round started and roles were assigned (after-only). Runs after typed handlers.</summary>
    public virtual void OnRoundStarted(RoundStartedEvent roundStarted) { }
    /// <summary>A round finished (after-only). Runs after typed handlers.</summary>
    public virtual void OnRoundEnded(RoundEndedEvent roundEnded) { }
    /// <summary>A respawn wave executed (after-only). Runs after typed handlers.</summary>
    public virtual void OnWaveSpawned(WaveSpawnedEvent waveSpawned) { }
    /// <summary>The warhead countdown started (after-only). Runs after typed handlers.</summary>
    public virtual void OnWarheadStarted(WarheadStartedEvent warheadStarted) { }
    /// <summary>The warhead detonated (after-only). Runs after typed handlers.</summary>
    public virtual void OnWarheadDetonated(WarheadDetonatedEvent warheadDetonated) { }
    /// <summary>An SCP role ability was invoked (after-only). Runs after typed handlers.</summary>
    public virtual void OnAbilityUsed(AbilityUsedEvent abilityUsed) { }
    /// <summary>A generator's activation started via its switch (after-only). Runs after typed handlers.</summary>
    public virtual void OnGeneratorStarted(GeneratorStartedEvent generatorStarted) { }
    /// <summary>A generator reached the engaged state (after-only). Runs after typed handlers.</summary>
    public virtual void OnGeneratorEngaged(GeneratorEngagedEvent generatorEngaged) { }
    /// <summary>A Tesla gate's windup completed against its target (after-only). Runs after typed handlers.</summary>
    public virtual void OnTeslaShocked(TeslaShockedEvent teslaShocked) { }
    /// <summary>The decontamination controller crossed a phase boundary (after-only). Runs after typed handlers.</summary>
    public virtual void OnDecontaminationPhaseChanged(DecontaminationPhaseChangedEvent decontaminationPhaseChanged) { }
    /// <summary>PlayerEscaped (after-only). Runs after typed handlers.</summary>
    public virtual void OnPlayerEscaped(PlayerEscapedEvent playerEscaped) { }
    /// <summary>PlayerTeleported (after-only). Runs after typed handlers.</summary>
    public virtual void OnPlayerTeleported(PlayerTeleportedEvent playerTeleported) { }
    /// <summary>AdminToyInteracted (after-only). Runs after typed handlers.</summary>
    public virtual void OnAdminToyInteracted(AdminToyInteractedEvent adminToyInteracted) { }
    /// <summary>LandlineUsed (after-only). Runs after typed handlers.</summary>
    public virtual void OnLandlineUsed(LandlineUsedEvent landlineUsed) { }
    /// <summary>PocketDimensionCaptured (after-only). Runs after typed handlers.</summary>
    public virtual void OnPocketDimensionCaptured(PocketDimensionCapturedEvent pocketDimensionCaptured) { }
    /// <summary>PocketDimensionEscaped (after-only). Runs after typed handlers.</summary>
    public virtual void OnPocketDimensionEscaped(PocketDimensionEscapedEvent pocketDimensionEscaped) { }
    /// <summary>PocketDimensionFailed (after-only). Runs after typed handlers.</summary>
    public virtual void OnPocketDimensionFailed(PocketDimensionFailedEvent pocketDimensionFailed) { }
    /// <summary>IntercomUsageStarted (after-only). Runs after typed handlers.</summary>
    public virtual void OnIntercomUsageStarted(IntercomUsageStartedEvent intercomUsageStarted) { }
    /// <summary>IntercomUsageEnded (after-only). Runs after typed handlers.</summary>
    public virtual void OnIntercomUsageEnded(IntercomUsageEndedEvent intercomUsageEnded) { }
    /// <summary>Scp914Activated (after-only). Runs after typed handlers.</summary>
    public virtual void OnScp914Activated(Scp914ActivatedEvent scp914Activated) { }
    /// <summary>ThrowableThrown (after-only). Runs after typed handlers.</summary>
    public virtual void OnThrowableThrown(ThrowableThrownEvent throwableThrown) { }
    /// <summary>WarheadCancelled (after-only). Runs after typed handlers.</summary>
    public virtual void OnWarheadCancelled(WarheadCancelledEvent warheadCancelled) { }
    /// <summary>PlayerHandcuffed (after-only). Runs after typed handlers.</summary>
    public virtual void OnPlayerHandcuffed(PlayerHandcuffedEvent playerHandcuffed) { }
    /// <summary>PlayerHandcuffsRemoved (after-only). Runs after typed handlers.</summary>
    public virtual void OnPlayerHandcuffsRemoved(PlayerHandcuffsRemovedEvent playerHandcuffsRemoved) { }
    /// <summary>CassieAnnouncementQueued (after-only). Runs after typed handlers.</summary>
    public virtual void OnCassieAnnouncementQueued(CassieAnnouncementQueuedEvent cassieAnnouncementQueued) { }
    /// <summary>SpectatingTargetChanged (after-only). Runs after typed handlers.</summary>
    public virtual void OnSpectatingTargetChanged(SpectatingTargetChangedEvent spectatingTargetChanged) { }
    /// <summary>RadioToggled (after-only). Runs after typed handlers.</summary>
    public virtual void OnRadioToggled(RadioToggledEvent radioToggled) { }
    /// <summary>WarheadLeverToggled (after-only). Runs after typed handlers.</summary>
    public virtual void OnWarheadLeverToggled(WarheadLeverToggledEvent warheadLeverToggled) { }
    /// <summary>GeneratorUnlocked (after-only). Runs after typed handlers.</summary>
    public virtual void OnGeneratorUnlocked(GeneratorUnlockedEvent generatorUnlocked) { }
    /// <summary>GeneratorDoorToggled (after-only). Runs after typed handlers.</summary>
    public virtual void OnGeneratorDoorToggled(GeneratorDoorToggledEvent generatorDoorToggled) { }
    /// <summary>GeneratorActivationStopped (after-only). Runs after typed handlers.</summary>
    public virtual void OnGeneratorActivationStopped(GeneratorActivationStoppedEvent generatorActivationStopped) { }
    /// <summary>VoiceChannelChanged (after-only). Runs after typed handlers.</summary>
    public virtual void OnVoiceChannelChanged(VoiceChannelChangedEvent voiceChannelChanged) { }
    /// <summary>MuteFlagsChanged (after-only). Runs after typed handlers.</summary>
    public virtual void OnMuteFlagsChanged(MuteFlagsChangedEvent muteFlagsChanged) { }
    /// <summary>RoundRestartRequested (after-only). Runs after typed handlers.</summary>
    public virtual void OnRoundRestartRequested(RoundRestartRequestedEvent roundRestartRequested) { }
    /// <summary>RoundRestarted (after-only). Runs after typed handlers.</summary>
    public virtual void OnRoundRestarted(RoundRestartedEvent roundRestarted) { }
    /// <summary>Scp914KnobChanged (after-only). Runs after typed handlers.</summary>
    public virtual void OnScp914KnobChanged(Scp914KnobChangedEvent scp914KnobChanged) { }
    /// <summary>GrenadeExploded (after-only). Runs after typed handlers.</summary>
    public virtual void OnGrenadeExploded(GrenadeExplodedEvent grenadeExploded) { }
    /// <summary>JailbirdAttacked (after-only). Runs after typed handlers.</summary>
    public virtual void OnJailbirdAttacked(JailbirdAttackedEvent jailbirdAttacked) { }
    /// <summary>JailbirdExploded (after-only). Runs after typed handlers.</summary>
    public virtual void OnJailbirdExploded(JailbirdExplodedEvent jailbirdExploded) { }
    /// <summary>Scp914CycleCompleted (after-only). Runs after typed handlers.</summary>
    public virtual void OnScp914CycleCompleted(Scp914CycleCompletedEvent scp914CycleCompleted) { }
    /// <summary>WarheadPanelUnlocked (after-only). Runs after typed handlers.</summary>
    public virtual void OnWarheadPanelUnlocked(WarheadPanelUnlockedEvent warheadPanelUnlocked) { }
    /// <summary>VoiceStartedTransmitting (after-only). Runs after typed handlers.</summary>
    public virtual void OnVoiceStartedTransmitting(VoiceStartedTransmittingEvent voiceStartedTransmitting) { }
    /// <summary>DryFired (after-only). Runs after typed handlers.</summary>
    public virtual void OnDryFired(DryFiredEvent dryFired) { }
    /// <summary>MicroHidExploded (after-only). Runs after typed handlers.</summary>
    public virtual void OnMicroHidExploded(MicroHidExplodedEvent microHidExploded) { }
    /// <summary>MicroHidWindDown (after-only). Runs after typed handlers.</summary>
    public virtual void OnMicroHidWindDown(MicroHidWindDownEvent microHidWindDown) { }
    /// <summary>BeforeCustomEffectApplied (before-only, cancellable). Runs after typed handlers.</summary>
    public virtual void OnBeforeCustomEffectApplied(BeforeCustomEffectAppliedEvent beforeCustomEffectApplied) { }
    /// <summary>CustomEffectApplied (after-only). Runs after typed handlers.</summary>
    public virtual void OnCustomEffectApplied(CustomEffectAppliedEvent customEffectApplied) { }
    /// <summary>CustomEffectRemoved (after-only). Runs after typed handlers.</summary>
    public virtual void OnCustomEffectRemoved(CustomEffectRemovedEvent customEffectRemoved) { }
    /// <summary>CustomEffectTicked (after-only). Runs after typed handlers.</summary>
    public virtual void OnCustomEffectTicked(CustomEffectTickedEvent customEffectTicked) { }

    public override string ToString() => $"{Name} '{Id}' v{Version}";
}

/// <summary>
/// Plugin with a typed JSON configuration. The host loads <see cref="Config"/> from
/// settings.json (creating defaults on first use) before <see cref="OnPluginEnabled"/>
/// runs; a missing configuration directory or an unreadable file falls back to defaults
/// with a logged error.
/// </summary>
public abstract class Plugin<TConfig> : Plugin where TConfig : class, new()
{
    /// <summary>Loaded configuration. Replaced only at activation.</summary>
    public TConfig Config { get; private set; } = new();

    public sealed override void OnEnabled()
    {
        Config = LoadConfig();
        OnPluginEnabled();
    }

    /// <summary>Runs after <see cref="Config"/> is loaded.</summary>
    protected abstract void OnPluginEnabled();

    protected virtual TConfig LoadConfig()
    {
        if (ConfigurationDirectory is null) return new TConfig();
        try { return LoadOrCreateConfig(new TConfig()); }
        catch (Exception error)
        {
            Log.Error($"Failed to load configuration, using defaults: {error.Message}");
            return new TConfig();
        }
    }

    /// <summary>Writes the current <see cref="Config"/> to settings.json.</summary>
    public void SaveConfig() => SaveConfigFile(Config);
}

/// <summary>A C# module registers services that other managed plugins can consume.</summary>
public abstract class SLForgeModule : Plugin
{
    public sealed override void OnEnabled() => OnRegister(Context);
    public sealed override void OnDisabled() => OnUnregister();
    public abstract void OnRegister(IModuleContext context);
    public virtual void OnUnregister() { }
}
