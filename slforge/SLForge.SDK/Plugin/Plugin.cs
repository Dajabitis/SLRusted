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
    readonly PluginCommandRegistry commands = new();
    readonly PluginCustomItemRegistry customItems;
    readonly PluginCustomEffectRegistry customEffects;

    // Cached error reporters: allocating one delegate per dispatch would put a
    // closure allocation on every event of every plugin.
    readonly Action<Exception> roleChangedError;
    readonly Action<Exception> playerError;
    readonly Action<Exception> damageError;
    readonly Action<Exception> beforeRoleError;
    readonly Action<Exception> diedError;
    readonly Action<Exception> healedError;
    readonly Action<Exception> effectError;
    readonly Action<Exception> connectionOpeningError;
    readonly Action<Exception> connectionOpenedError;
    readonly Action<Exception> connectionClosedError;
    readonly Action<Exception> itemPickedUpError;
    readonly Action<Exception> itemDroppedError;
    readonly Action<Exception> itemSelectedError;
    readonly Action<Exception> itemRemovedError;
    readonly Action<Exception> itemUseStartedError;
    readonly Action<Exception> itemUseActivatedError;
    readonly Action<Exception> itemUseCompletedError;
    readonly Action<Exception> itemUseCancelledError;
    readonly Action<Exception> shotFiredError;
    readonly Action<Exception> attachmentChangedError;
    readonly Action<Exception> reloadStartedError;
    readonly Action<Exception> reloadCompletedError;
    readonly Action<Exception> reloadCancelledError;
    readonly Action<Exception> doorInteractedError;
    readonly Action<Exception> elevatorUsedError;
    readonly Action<Exception> lockerToggledError;
    readonly Action<Exception> roundStartedError;
    readonly Action<Exception> waitingForPlayersEnteredError;
    readonly Action<Exception> roundEndedError;
    readonly Action<Exception> waveSpawnedError;
    readonly Action<Exception> warheadStartedError;
    readonly Action<Exception> warheadDetonatedError;
    readonly Action<Exception> abilityUsedError;
    readonly Action<Exception> generatorStartedError;
    readonly Action<Exception> generatorEngagedError;
    readonly Action<Exception> teslaShockedError;
    readonly Action<Exception> decontaminationPhaseChangedError;
    readonly Action<Exception> playerEscapedError;
    readonly Action<Exception> playerTeleportedError;
    readonly Action<Exception> adminToyInteractedError;
    readonly Action<Exception> audioLogPlaybackError;
    readonly Action<Exception> landlineUsedError;
    readonly Action<Exception> pocketDimensionCapturedError;
    readonly Action<Exception> pocketDimensionEscapedError;
    readonly Action<Exception> pocketDimensionFailedError;
    readonly Action<Exception> intercomUsageStartedError;
    readonly Action<Exception> intercomUsageEndedError;
    readonly Action<Exception> scp914ActivatedError;
    readonly Action<Exception> throwableThrownError;
    readonly Action<Exception> warheadCancelledError;
    readonly Action<Exception> playerHandcuffedError;
    readonly Action<Exception> playerHandcuffsRemovedError;
    readonly Action<Exception> cassieAnnouncementQueuedError;
    readonly Action<Exception> spectatingTargetChangedError;
    readonly Action<Exception> radioToggledError;
    readonly Action<Exception> warheadLeverToggledError;
    readonly Action<Exception> generatorUnlockedError;
    readonly Action<Exception> generatorDoorToggledError;
    readonly Action<Exception> generatorActivationStoppedError;
    readonly Action<Exception> voiceChannelChangedError;
    readonly Action<Exception> muteFlagsChangedError;
    readonly Action<Exception> roundRestartRequestedError;
    readonly Action<Exception> roundRestartedError;
    readonly Action<Exception> scp914KnobChangedError;
    readonly Action<Exception> grenadeExplodedError;
    readonly Action<Exception> jailbirdAttackedError;
    readonly Action<Exception> jailbirdExplodedError;
    readonly Action<Exception> scp914CycleCompletedError;
    readonly Action<Exception> warheadPanelUnlockedError;
    readonly Action<Exception> voiceStartedTransmittingError;
    readonly Action<Exception> dryFiredError;
    readonly Action<Exception> microHidExplodedError;
    readonly Action<Exception> microHidWindDownError;
    readonly Action<Exception> beforeCustomEffectAppliedError;
    readonly Action<Exception> customEffectAppliedError;
    readonly Action<Exception> customEffectRemovedError;
    readonly Action<Exception> customEffectTickedError;

    protected Plugin()
    {
        subscriptions = new(Defer);
        customItems = new(() => Id);
        customEffects = new(() => Id);
        subscriptions.DamageInterestChanged = () => DamageInterestChanged?.Invoke();
        roleChangedError = error => Log.Error($"RoleChanged handler failed: {error}");
        playerError = error => Log.Error($"Player event handler failed: {error}");
        damageError = error => Log.Error($"BeforeDamage handler failed: {error}");
        beforeRoleError = error => Log.Error($"BeforeRoleChange handler failed: {error}");
        diedError = error => Log.Error($"PlayerDied handler failed: {error}");
        healedError = error => Log.Error($"PlayerHealed handler failed: {error}");
        effectError = error => Log.Error($"EffectStateChanged handler failed: {error}");
        connectionOpeningError = error => Log.Error($"ConnectionOpening handler failed: {error}");
        connectionOpenedError = error => Log.Error($"ConnectionOpened handler failed: {error}");
        connectionClosedError = error => Log.Error($"ConnectionClosed handler failed: {error}");
        itemPickedUpError = error => Log.Error($"ItemPickedUp handler failed: {error}");
        itemDroppedError = error => Log.Error($"ItemDropped handler failed: {error}");
        itemSelectedError = error => Log.Error($"ItemSelected handler failed: {error}");
        itemRemovedError = error => Log.Error($"ItemRemoved handler failed: {error}");
        itemUseStartedError = error => Log.Error($"ItemUseStarted handler failed: {error}");
        itemUseActivatedError = error => Log.Error($"ItemUseActivated handler failed: {error}");
        itemUseCompletedError = error => Log.Error($"ItemUseCompleted handler failed: {error}");
        itemUseCancelledError = error => Log.Error($"ItemUseCancelled handler failed: {error}");
        shotFiredError = error => Log.Error($"ShotFired handler failed: {error}");
        attachmentChangedError = error => Log.Error($"AttachmentChanged handler failed: {error}");
        reloadStartedError = error => Log.Error($"ReloadStarted handler failed: {error}");
        reloadCompletedError = error => Log.Error($"ReloadCompleted handler failed: {error}");
        reloadCancelledError = error => Log.Error($"ReloadCancelled handler failed: {error}");
        doorInteractedError = error => Log.Error($"DoorInteracted handler failed: {error}");
        elevatorUsedError = error => Log.Error($"ElevatorUsed handler failed: {error}");
        lockerToggledError = error => Log.Error($"LockerToggled handler failed: {error}");
        roundStartedError = error => Log.Error($"RoundStarted handler failed: {error}");
        waitingForPlayersEnteredError = error => Log.Error($"WaitingForPlayersEntered handler failed: {error}");
        roundEndedError = error => Log.Error($"RoundEnded handler failed: {error}");
        waveSpawnedError = error => Log.Error($"WaveSpawned handler failed: {error}");
        warheadStartedError = error => Log.Error($"WarheadStarted handler failed: {error}");
        warheadDetonatedError = error => Log.Error($"WarheadDetonated handler failed: {error}");
        abilityUsedError = error => Log.Error($"AbilityUsed handler failed: {error}");
        generatorStartedError = error => Log.Error($"GeneratorStarted handler failed: {error}");
        generatorEngagedError = error => Log.Error($"GeneratorEngaged handler failed: {error}");
        teslaShockedError = error => Log.Error($"TeslaShocked handler failed: {error}");
        decontaminationPhaseChangedError = error => Log.Error($"DecontaminationPhaseChanged handler failed: {error}");
        playerEscapedError = error => Log.Error($"PlayerEscaped handler failed: {error}");
        playerTeleportedError = error => Log.Error($"PlayerTeleported handler failed: {error}");
        adminToyInteractedError = error => Log.Error($"AdminToyInteracted handler failed: {error}");
        audioLogPlaybackError = error => Log.Error($"AudioLogPlaybackStarted handler failed: {error}");
        landlineUsedError = error => Log.Error($"LandlineUsed handler failed: {error}");
        pocketDimensionCapturedError = error => Log.Error($"PocketDimensionCaptured handler failed: {error}");
        pocketDimensionEscapedError = error => Log.Error($"PocketDimensionEscaped handler failed: {error}");
        pocketDimensionFailedError = error => Log.Error($"PocketDimensionFailed handler failed: {error}");
        intercomUsageStartedError = error => Log.Error($"IntercomUsageStarted handler failed: {error}");
        intercomUsageEndedError = error => Log.Error($"IntercomUsageEnded handler failed: {error}");
        scp914ActivatedError = error => Log.Error($"Scp914Activated handler failed: {error}");
        throwableThrownError = error => Log.Error($"ThrowableThrown handler failed: {error}");
        warheadCancelledError = error => Log.Error($"WarheadCancelled handler failed: {error}");
        playerHandcuffedError = error => Log.Error($"PlayerHandcuffed handler failed: {error}");
        playerHandcuffsRemovedError = error => Log.Error($"PlayerHandcuffsRemoved handler failed: {error}");
        cassieAnnouncementQueuedError = error => Log.Error($"CassieAnnouncementQueued handler failed: {error}");
        spectatingTargetChangedError = error => Log.Error($"SpectatingTargetChanged handler failed: {error}");
        radioToggledError = error => Log.Error($"RadioToggled handler failed: {error}");
        warheadLeverToggledError = error => Log.Error($"WarheadLeverToggled handler failed: {error}");
        generatorUnlockedError = error => Log.Error($"GeneratorUnlocked handler failed: {error}");
        generatorDoorToggledError = error => Log.Error($"GeneratorDoorToggled handler failed: {error}");
        generatorActivationStoppedError = error => Log.Error($"GeneratorActivationStopped handler failed: {error}");
        voiceChannelChangedError = error => Log.Error($"VoiceChannelChanged handler failed: {error}");
        muteFlagsChangedError = error => Log.Error($"MuteFlagsChanged handler failed: {error}");
        roundRestartRequestedError = error => Log.Error($"RoundRestartRequested handler failed: {error}");
        roundRestartedError = error => Log.Error($"RoundRestarted handler failed: {error}");
        scp914KnobChangedError = error => Log.Error($"Scp914KnobChanged handler failed: {error}");
        grenadeExplodedError = error => Log.Error($"GrenadeExploded handler failed: {error}");
        jailbirdAttackedError = error => Log.Error($"JailbirdAttacked handler failed: {error}");
        jailbirdExplodedError = error => Log.Error($"JailbirdExploded handler failed: {error}");
        scp914CycleCompletedError = error => Log.Error($"Scp914CycleCompleted handler failed: {error}");
        warheadPanelUnlockedError = error => Log.Error($"WarheadPanelUnlocked handler failed: {error}");
        voiceStartedTransmittingError = error => Log.Error($"VoiceStartedTransmitting handler failed: {error}");
        dryFiredError = error => Log.Error($"DryFired handler failed: {error}");
        microHidExplodedError = error => Log.Error($"MicroHidExploded handler failed: {error}");
        microHidWindDownError = error => Log.Error($"MicroHidWindDown handler failed: {error}");
        beforeCustomEffectAppliedError = error => Log.Error($"BeforeCustomEffectApplied handler failed: {error}");
        customEffectAppliedError = error => Log.Error($"CustomEffectApplied handler failed: {error}");
        customEffectRemovedError = error => Log.Error($"CustomEffectRemoved handler failed: {error}");
        customEffectTickedError = error => Log.Error($"CustomEffectTicked handler failed: {error}");
        InitializePublicContent();
    }

    /// <summary>Raised when damage subscription state changes (host interest publishing).</summary>
    internal event Action? DamageInterestChanged;

    internal bool HasDamageSubscribers => subscriptions.HasDamageSubscribers;

    internal bool HasBeforeRoleSubscribers => subscriptions.HasBeforeRoleSubscribers;

    internal bool HasDiedSubscribers => subscriptions.HasDiedSubscribers;
    internal bool HasHealedSubscribers => subscriptions.HasHealedSubscribers;
    internal bool HasEffectSubscribers => subscriptions.HasEffectSubscribers;
    internal bool HasConnectionOpeningSubscribers => subscriptions.HasConnectionOpeningSubscribers;
    internal bool HasConnectionOpenedSubscribers => subscriptions.HasConnectionOpenedSubscribers;
    internal bool HasConnectionClosedSubscribers => subscriptions.HasConnectionClosedSubscribers;
    internal bool HasItemPickedUpSubscribers => subscriptions.HasItemPickedUpSubscribers;
    internal bool HasItemDroppedSubscribers => subscriptions.HasItemDroppedSubscribers;
    internal bool HasItemSelectedSubscribers => subscriptions.HasItemSelectedSubscribers;
    internal bool HasItemRemovedSubscribers => subscriptions.HasItemRemovedSubscribers;
    internal bool HasItemUseSubscribers => subscriptions.HasItemUseSubscribers;
    internal bool HasItemUseStartedSubscribers => subscriptions.HasItemUseStartedSubscribers;
    internal bool HasItemUseActivatedSubscribers => subscriptions.HasItemUseActivatedSubscribers;
    internal bool HasItemUseCompletedSubscribers => subscriptions.HasItemUseCompletedSubscribers;
    internal bool HasItemUseCancelledSubscribers => subscriptions.HasItemUseCancelledSubscribers;
    internal bool HasShotFiredSubscribers => subscriptions.HasShotFiredSubscribers;
    internal bool HasAttachmentChangedSubscribers => subscriptions.HasAttachmentChangedSubscribers;
    internal bool HasReloadSubscribers => subscriptions.HasReloadSubscribers;
    internal bool HasReloadStartedSubscribers => subscriptions.HasReloadStartedSubscribers;
    internal bool HasReloadCompletedSubscribers => subscriptions.HasReloadCompletedSubscribers;
    internal bool HasReloadCancelledSubscribers => subscriptions.HasReloadCancelledSubscribers;
    internal bool HasDoorInteractedSubscribers => subscriptions.HasDoorInteractedSubscribers;
    internal bool HasElevatorUsedSubscribers => subscriptions.HasElevatorUsedSubscribers;
    internal bool HasLockerToggledSubscribers => subscriptions.HasLockerToggledSubscribers;
    internal bool HasRoundStartedSubscribers => subscriptions.HasRoundStartedSubscribers;
    internal bool HasWaitingForPlayersEnteredSubscribers => subscriptions.HasWaitingForPlayersEnteredSubscribers;
    internal bool HasRoundEndedSubscribers => subscriptions.HasRoundEndedSubscribers;
    internal bool HasWaveSpawnedSubscribers => subscriptions.HasWaveSpawnedSubscribers;
    internal bool HasWarheadSubscribers => subscriptions.HasWarheadSubscribers;
    internal bool HasWarheadStartedSubscribers => subscriptions.HasWarheadStartedSubscribers;
    internal bool HasWarheadDetonatedSubscribers => subscriptions.HasWarheadDetonatedSubscribers;
    internal bool HasAbilityUsedSubscribers => subscriptions.HasAbilityUsedSubscribers;
    internal bool HasGeneratorStartedSubscribers => subscriptions.HasGeneratorStartedSubscribers;
    internal bool HasGeneratorEngagedSubscribers => subscriptions.HasGeneratorEngagedSubscribers;
    internal bool HasTeslaShockedSubscribers => subscriptions.HasTeslaShockedSubscribers;
    internal bool HasDecontaminationPhaseChangedSubscribers => subscriptions.HasDecontaminationPhaseChangedSubscribers;
    internal bool HasPlayerEscapedSubscribers => subscriptions.HasPlayerEscapedSubscribers;
    internal bool HasPlayerTeleportedSubscribers => subscriptions.HasPlayerTeleportedSubscribers;
    internal bool HasAdminToyInteractedSubscribers => subscriptions.HasAdminToyInteractedSubscribers;
    internal bool HasAudioLogPlaybackStartedSubscribers => subscriptions.HasAudioLogPlaybackStartedSubscribers;
    internal bool HasLandlineUsedSubscribers => subscriptions.HasLandlineUsedSubscribers;
    internal bool HasPocketDimensionCapturedSubscribers => subscriptions.HasPocketDimensionCapturedSubscribers;
    internal bool HasPocketDimensionEscapedSubscribers => subscriptions.HasPocketDimensionEscapedSubscribers;
    internal bool HasPocketDimensionFailedSubscribers => subscriptions.HasPocketDimensionFailedSubscribers;
    internal bool HasIntercomUsageStartedSubscribers => subscriptions.HasIntercomUsageStartedSubscribers;
    internal bool HasIntercomUsageEndedSubscribers => subscriptions.HasIntercomUsageEndedSubscribers;
    internal bool HasScp914ActivatedSubscribers => subscriptions.HasScp914ActivatedSubscribers;
    internal bool HasThrowableThrownSubscribers => subscriptions.HasThrowableThrownSubscribers;
    internal bool HasWarheadCancelledSubscribers => subscriptions.HasWarheadCancelledSubscribers;
    internal bool HasPlayerHandcuffedSubscribers => subscriptions.HasPlayerHandcuffedSubscribers;
    internal bool HasPlayerHandcuffsRemovedSubscribers => subscriptions.HasPlayerHandcuffsRemovedSubscribers;
    internal bool HasCassieAnnouncementQueuedSubscribers => subscriptions.HasCassieAnnouncementQueuedSubscribers;
    internal bool HasSpectatingTargetChangedSubscribers => subscriptions.HasSpectatingTargetChangedSubscribers;
    internal bool HasRadioToggledSubscribers => subscriptions.HasRadioToggledSubscribers;
    internal bool HasWarheadLeverToggledSubscribers => subscriptions.HasWarheadLeverToggledSubscribers;
    internal bool HasGeneratorUnlockedSubscribers => subscriptions.HasGeneratorUnlockedSubscribers;
    internal bool HasGeneratorDoorToggledSubscribers => subscriptions.HasGeneratorDoorToggledSubscribers;
    internal bool HasGeneratorActivationStoppedSubscribers => subscriptions.HasGeneratorActivationStoppedSubscribers;
    internal bool HasVoiceChannelChangedSubscribers => subscriptions.HasVoiceChannelChangedSubscribers;
    internal bool HasMuteFlagsChangedSubscribers => subscriptions.HasMuteFlagsChangedSubscribers;
    internal bool HasRoundRestartRequestedSubscribers => subscriptions.HasRoundRestartRequestedSubscribers;
    internal bool HasRoundRestartedSubscribers => subscriptions.HasRoundRestartedSubscribers;
    internal bool HasScp914KnobChangedSubscribers => subscriptions.HasScp914KnobChangedSubscribers;
    internal bool HasGrenadeExplodedSubscribers => subscriptions.HasGrenadeExplodedSubscribers;
    internal bool HasJailbirdAttackedSubscribers => subscriptions.HasJailbirdAttackedSubscribers;
    internal bool HasJailbirdExplodedSubscribers => subscriptions.HasJailbirdExplodedSubscribers;
    internal bool HasScp914CycleCompletedSubscribers => subscriptions.HasScp914CycleCompletedSubscribers;
    internal bool HasWarheadPanelUnlockedSubscribers => subscriptions.HasWarheadPanelUnlockedSubscribers;
    internal bool HasVoiceStartedTransmittingSubscribers => subscriptions.HasVoiceStartedTransmittingSubscribers;
    internal bool HasDryFiredSubscribers => subscriptions.HasDryFiredSubscribers;
    internal bool HasMicroHidExplodedSubscribers => subscriptions.HasMicroHidExplodedSubscribers;
    internal bool HasMicroHidWindDownSubscribers => subscriptions.HasMicroHidWindDownSubscribers;
    internal bool HasBeforeCustomEffectAppliedSubscribers => subscriptions.HasBeforeCustomEffectAppliedSubscribers;
    internal bool HasCustomEffectAppliedSubscribers => subscriptions.HasCustomEffectAppliedSubscribers;
    internal bool HasCustomEffectRemovedSubscribers => subscriptions.HasCustomEffectRemovedSubscribers;
    internal bool HasCustomEffectTickedSubscribers => subscriptions.HasCustomEffectTickedSubscribers;

    internal void DispatchDiedTyped(PlayerDiedEvent value) =>
        subscriptions.DispatchDied(value, diedError);

    internal void DispatchHealedTyped(PlayerHealedEvent value) =>
        subscriptions.DispatchHealed(value, healedError);

    internal void DispatchEffectTyped(EffectStateChangedEvent value) =>
        subscriptions.DispatchEffect(value, effectError);

    internal void DispatchBeforeRoleChangeTyped(BeforeRoleChangeEvent value) =>
        subscriptions.DispatchBeforeRoleChange(value, beforeRoleError);

    internal void DispatchDamageTyped(BeforeDamageEvent value) =>
        subscriptions.DispatchDamage(value, damageError);

    internal void DispatchConnectionOpeningTyped(ConnectionOpeningEvent value) =>
        subscriptions.DispatchConnectionOpening(value, connectionOpeningError);

    internal void DispatchConnectionOpenedTyped(ConnectionEvent value) =>
        subscriptions.DispatchConnectionOpened(value, connectionOpenedError);

    internal void DispatchConnectionClosedTyped(ConnectionEvent value) =>
        subscriptions.DispatchConnectionClosed(value, connectionClosedError);

    internal void DispatchItemPickedUpTyped(ItemPickedUpEvent value) =>
        subscriptions.DispatchItemPickedUp(value, itemPickedUpError);

    internal void DispatchItemDroppedTyped(ItemDroppedEvent value) =>
        subscriptions.DispatchItemDropped(value, itemDroppedError);

    internal void DispatchItemSelectedTyped(ItemSelectedEvent value) =>
        subscriptions.DispatchItemSelected(value, itemSelectedError);

    internal void DispatchItemRemovedTyped(ItemRemovedEvent value) =>
        subscriptions.DispatchItemRemoved(value, itemRemovedError);

    internal void DispatchItemUseStartedTyped(ItemUseStartedEvent value) =>
        subscriptions.DispatchItemUseStarted(value, itemUseStartedError);

    internal void DispatchItemUseActivatedTyped(ItemUseActivatedEvent value) =>
        subscriptions.DispatchItemUseActivated(value, itemUseActivatedError);

    internal void DispatchItemUseCompletedTyped(ItemUseCompletedEvent value) =>
        subscriptions.DispatchItemUseCompleted(value, itemUseCompletedError);

    internal void DispatchItemUseCancelledTyped(ItemUseCancelledEvent value) =>
        subscriptions.DispatchItemUseCancelled(value, itemUseCancelledError);

    internal void DispatchShotFiredTyped(ShotFiredEvent value) =>
        subscriptions.DispatchShotFired(value, shotFiredError);

    internal void DispatchAttachmentChangedTyped(AttachmentChangedEvent value) =>
        subscriptions.DispatchAttachmentChanged(value, attachmentChangedError);

    internal void DispatchReloadStartedTyped(ReloadStartedEvent value) =>
        subscriptions.DispatchReloadStarted(value, reloadStartedError);

    internal void DispatchReloadCompletedTyped(ReloadCompletedEvent value) =>
        subscriptions.DispatchReloadCompleted(value, reloadCompletedError);

    internal void DispatchReloadCancelledTyped(ReloadCancelledEvent value) =>
        subscriptions.DispatchReloadCancelled(value, reloadCancelledError);

    internal void DispatchDoorInteractedTyped(DoorInteractedEvent value) =>
        subscriptions.DispatchDoorInteracted(value, doorInteractedError);

    internal void DispatchElevatorUsedTyped(ElevatorUsedEvent value) =>
        subscriptions.DispatchElevatorUsed(value, elevatorUsedError);

    internal void DispatchLockerToggledTyped(LockerToggledEvent value) =>
        subscriptions.DispatchLockerToggled(value, lockerToggledError);

    internal void DispatchRoundStartedTyped(RoundStartedEvent value) =>
        subscriptions.DispatchRoundStarted(value, roundStartedError);
    internal void DispatchWaitingForPlayersEnteredTyped(WaitingForPlayersEnteredEvent value) =>
        subscriptions.DispatchWaitingForPlayersEntered(value, waitingForPlayersEnteredError);

    internal void DispatchRoundEndedTyped(RoundEndedEvent value) =>
        subscriptions.DispatchRoundEnded(value, roundEndedError);

    internal void DispatchWaveSpawnedTyped(WaveSpawnedEvent value) =>
        subscriptions.DispatchWaveSpawned(value, waveSpawnedError);

    internal void DispatchWarheadStartedTyped(WarheadStartedEvent value) =>
        subscriptions.DispatchWarheadStarted(value, warheadStartedError);

    internal void DispatchWarheadDetonatedTyped(WarheadDetonatedEvent value) =>
        subscriptions.DispatchWarheadDetonated(value, warheadDetonatedError);

    internal void DispatchAbilityUsedTyped(AbilityUsedEvent value) =>
        subscriptions.DispatchAbilityUsed(value, abilityUsedError);

    internal void DispatchGeneratorStartedTyped(GeneratorStartedEvent value) =>
        subscriptions.DispatchGeneratorStarted(value, generatorStartedError);

    internal void DispatchGeneratorEngagedTyped(GeneratorEngagedEvent value) =>
        subscriptions.DispatchGeneratorEngaged(value, generatorEngagedError);

    internal void DispatchTeslaShockedTyped(TeslaShockedEvent value) =>
        subscriptions.DispatchTeslaShocked(value, teslaShockedError);

    internal void DispatchDecontaminationPhaseChangedTyped(DecontaminationPhaseChangedEvent value) =>
        subscriptions.DispatchDecontaminationPhaseChanged(value, decontaminationPhaseChangedError);

    internal void DispatchPlayerEscapedTyped(PlayerEscapedEvent value) =>
        subscriptions.DispatchPlayerEscaped(value, playerEscapedError);
    internal void DispatchPlayerTeleportedTyped(PlayerTeleportedEvent value) =>
        subscriptions.DispatchPlayerTeleported(value, playerTeleportedError);
    internal void DispatchAdminToyInteractedTyped(AdminToyInteractedEvent value) =>
        subscriptions.DispatchAdminToyInteracted(value, adminToyInteractedError);
    internal void DispatchAudioLogPlaybackStartedTyped(AudioLogPlaybackStartedEvent value) =>
        subscriptions.DispatchAudioLogPlaybackStarted(value, audioLogPlaybackError);

    internal void DispatchLandlineUsedTyped(LandlineUsedEvent value) =>
        subscriptions.DispatchLandlineUsed(value, landlineUsedError);
    internal void DispatchPocketDimensionCapturedTyped(PocketDimensionCapturedEvent value) =>
        subscriptions.DispatchPocketDimensionCaptured(value, pocketDimensionCapturedError);
    internal void DispatchPocketDimensionEscapedTyped(PocketDimensionEscapedEvent value) =>
        subscriptions.DispatchPocketDimensionEscaped(value, pocketDimensionEscapedError);
    internal void DispatchPocketDimensionFailedTyped(PocketDimensionFailedEvent value) =>
        subscriptions.DispatchPocketDimensionFailed(value, pocketDimensionFailedError);
    internal void DispatchIntercomUsageStartedTyped(IntercomUsageStartedEvent value) =>
        subscriptions.DispatchIntercomUsageStarted(value, intercomUsageStartedError);
    internal void DispatchIntercomUsageEndedTyped(IntercomUsageEndedEvent value) =>
        subscriptions.DispatchIntercomUsageEnded(value, intercomUsageEndedError);
    internal void DispatchScp914ActivatedTyped(Scp914ActivatedEvent value) =>
        subscriptions.DispatchScp914Activated(value, scp914ActivatedError);
    internal void DispatchThrowableThrownTyped(ThrowableThrownEvent value) =>
        subscriptions.DispatchThrowableThrown(value, throwableThrownError);
    internal void DispatchWarheadCancelledTyped(WarheadCancelledEvent value) =>
        subscriptions.DispatchWarheadCancelled(value, warheadCancelledError);

    internal void DispatchPlayerHandcuffedTyped(PlayerHandcuffedEvent value) =>
        subscriptions.DispatchPlayerHandcuffed(value, playerHandcuffedError);
    internal void DispatchPlayerHandcuffsRemovedTyped(PlayerHandcuffsRemovedEvent value) =>
        subscriptions.DispatchPlayerHandcuffsRemoved(value, playerHandcuffsRemovedError);
    internal void DispatchCassieAnnouncementQueuedTyped(CassieAnnouncementQueuedEvent value) =>
        subscriptions.DispatchCassieAnnouncementQueued(value, cassieAnnouncementQueuedError);
    internal void DispatchSpectatingTargetChangedTyped(SpectatingTargetChangedEvent value) =>
        subscriptions.DispatchSpectatingTargetChanged(value, spectatingTargetChangedError);
    internal void DispatchRadioToggledTyped(RadioToggledEvent value) =>
        subscriptions.DispatchRadioToggled(value, radioToggledError);
    internal void DispatchWarheadLeverToggledTyped(WarheadLeverToggledEvent value) =>
        subscriptions.DispatchWarheadLeverToggled(value, warheadLeverToggledError);
    internal void DispatchGeneratorUnlockedTyped(GeneratorUnlockedEvent value) =>
        subscriptions.DispatchGeneratorUnlocked(value, generatorUnlockedError);
    internal void DispatchGeneratorDoorToggledTyped(GeneratorDoorToggledEvent value) =>
        subscriptions.DispatchGeneratorDoorToggled(value, generatorDoorToggledError);
    internal void DispatchGeneratorActivationStoppedTyped(GeneratorActivationStoppedEvent value) =>
        subscriptions.DispatchGeneratorActivationStopped(value, generatorActivationStoppedError);

    internal void DispatchVoiceChannelChangedTyped(VoiceChannelChangedEvent value) =>
        subscriptions.DispatchVoiceChannelChanged(value, voiceChannelChangedError);
    internal void DispatchMuteFlagsChangedTyped(MuteFlagsChangedEvent value) =>
        subscriptions.DispatchMuteFlagsChanged(value, muteFlagsChangedError);
    internal void DispatchRoundRestartRequestedTyped(RoundRestartRequestedEvent value) =>
        subscriptions.DispatchRoundRestartRequested(value, roundRestartRequestedError);
    internal void DispatchRoundRestartedTyped(RoundRestartedEvent value) =>
        subscriptions.DispatchRoundRestarted(value, roundRestartedError);
    internal void DispatchScp914KnobChangedTyped(Scp914KnobChangedEvent value) =>
        subscriptions.DispatchScp914KnobChanged(value, scp914KnobChangedError);
    internal void DispatchGrenadeExplodedTyped(GrenadeExplodedEvent value) =>
        subscriptions.DispatchGrenadeExploded(value, grenadeExplodedError);

    internal void DispatchJailbirdAttackedTyped(JailbirdAttackedEvent value) =>
        subscriptions.DispatchJailbirdAttacked(value, jailbirdAttackedError);
    internal void DispatchJailbirdExplodedTyped(JailbirdExplodedEvent value) =>
        subscriptions.DispatchJailbirdExploded(value, jailbirdExplodedError);
    internal void DispatchScp914CycleCompletedTyped(Scp914CycleCompletedEvent value) =>
        subscriptions.DispatchScp914CycleCompleted(value, scp914CycleCompletedError);
    internal void DispatchWarheadPanelUnlockedTyped(WarheadPanelUnlockedEvent value) =>
        subscriptions.DispatchWarheadPanelUnlocked(value, warheadPanelUnlockedError);
    internal void DispatchVoiceStartedTransmittingTyped(VoiceStartedTransmittingEvent value) =>
        subscriptions.DispatchVoiceStartedTransmitting(value, voiceStartedTransmittingError);

    internal void DispatchDryFiredTyped(DryFiredEvent value) =>
        subscriptions.DispatchDryFired(value, dryFiredError);
    internal void DispatchMicroHidExplodedTyped(MicroHidExplodedEvent value) =>
        subscriptions.DispatchMicroHidExploded(value, microHidExplodedError);
    internal void DispatchMicroHidWindDownTyped(MicroHidWindDownEvent value) =>
        subscriptions.DispatchMicroHidWindDown(value, microHidWindDownError);

    internal void DispatchBeforeCustomEffectAppliedTyped(BeforeCustomEffectAppliedEvent value) =>
        subscriptions.DispatchBeforeCustomEffectApplied(value, beforeCustomEffectAppliedError);
    internal void DispatchCustomEffectAppliedTyped(CustomEffectAppliedEvent value) =>
        subscriptions.DispatchCustomEffectApplied(value, customEffectAppliedError);
    internal void DispatchCustomEffectRemovedTyped(CustomEffectRemovedEvent value) =>
        subscriptions.DispatchCustomEffectRemoved(value, customEffectRemovedError);
    internal bool HasScp914OutcomeSubscribers => subscriptions.HasScp914OutcomeSubscribers;

    internal void DispatchScp914OutcomeTyped(Scp914ItemOutcomeEvent value) =>
        subscriptions.DispatchScp914Outcome(value,
            error => Log.Error($"Scp914ItemOutcome handler failed: {error}"));

    internal bool HasFirearmAdsSubscribers => subscriptions.HasFirearmAdsSubscribers;

    internal void DispatchFirearmAdsChangedTyped(FirearmAdsChangedEvent value) =>
        subscriptions.DispatchFirearmAdsChanged(value,
            error => Log.Error($"FirearmAdsChanged handler failed: {error}"));

    internal bool HasScp049ResurrectionSubscribers => subscriptions.HasScp049ResurrectionSubscribers;

    internal void DispatchScp049ResurrectionTyped(Scp049ResurrectionCompletedEvent value) =>
        subscriptions.DispatchScp049Resurrection(value,
            error => Log.Error($"Scp049ResurrectionCompleted handler failed: {error}"));

    internal void DispatchCustomEffectTickedTyped(CustomEffectTickedEvent value) =>
        subscriptions.DispatchCustomEffectTicked(value, customEffectTickedError);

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

    /// <summary>Plugin commands bound to this instance/generation. See <see cref="IPluginCommands"/>.</summary>
    public IPluginCommands Commands => commands;

    /// <summary>Custom item types bound to this instance/generation. See <see cref="IPluginCustomItems"/>.</summary>
    public IPluginCustomItems CustomItems => customItems;

    /// <summary>Custom effect types bound to this instance/generation. See <see cref="IPluginCustomEffects"/>.</summary>
    public IPluginCustomEffects CustomEffects => customEffects;

    internal bool TryDispatchCommand(PluginCommandContext context, out string? response)
    {
        try
        {
            return commands.TryDispatch(context, out response);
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

    internal string[] CommandNames => commands.PrimaryNames();

    internal void ClearCommandRegistrations() => commands.Clear();

    internal int ClearCustomItemRegistrations() => customItems.Clear();

    internal int ClearCustomEffectRegistrations() => customEffects.Clear();

    internal bool HasRoleChangedSubscribers => subscriptions.HasRoleChangedSubscribers;

    internal bool HasPlayerSubscribers(int kind) => subscriptions.HasPlayerSubscribers(kind);

    internal void DispatchPlayerTyped(int kind, PlayerEvent value) =>
        subscriptions.DispatchPlayer(kind, value, playerError);

    internal void DispatchRoleChangedTyped(RoleChangedEvent value) =>
        subscriptions.DispatchRoleChanged(value, roleChangedError);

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
    /// Continuations after incomplete awaits run on the thread pool — post back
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

    public abstract void OnEnabled();
    public abstract void OnDisabled();

    /// <summary>A Mirror connection is about to be registered. Cancelling rejects it.</summary>
    public virtual void OnConnectionOpening(ConnectionOpeningEvent connection) { }
    /// <summary>A Mirror connection was registered. Typed subscribers do not exist for connection events; this virtual is the only handler.</summary>
    public virtual void OnConnectionOpened(ConnectionEvent connection) { }
    /// <summary>A previously registered Mirror connection was removed. Virtual-only, like <see cref="OnConnectionOpened"/>.</summary>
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
