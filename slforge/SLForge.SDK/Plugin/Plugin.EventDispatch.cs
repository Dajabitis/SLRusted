namespace SLForge.SDK.Plugin;

public abstract partial class Plugin
{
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

    internal void DispatchItemPickedUpTyped(ItemPickedUpEvent value) =>
        DispatchSubscribers(subscriptions.ItemPickedUpChannel, value, "ItemPickedUp");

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
}
