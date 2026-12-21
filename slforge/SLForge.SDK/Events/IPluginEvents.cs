namespace SLForge.SDK.Events;

/// <summary>Typed event subscriptions owned by one plugin instance/generation.</summary>
/// <remarks>Registration does not guarantee delivery by every host configuration.</remarks>
public interface IPluginEvents
{
    /// <summary>Observe a committed SCP-914 item conversion.</summary>
    IDisposable Scp914ItemOutcome(Action<Scp914ItemOutcomeEvent> handler, int priority = 0);
    /// <summary>Observe a committed aim-state edge for the equipped firearm.</summary>
    IDisposable FirearmAdsChanged(Action<FirearmAdsChangedEvent> handler, int priority = 0);
    /// <summary>Observe a committed SCP-049 conversion. This is informational only.</summary>
    IDisposable Scp049ResurrectionCompleted(Action<Scp049ResurrectionCompletedEvent> handler, int priority = 0);
    /// <summary>Scoped player lifecycle callbacks and synchronous staged decisions.</summary>
    PlayerSubscriptions Player { get; }

    /// <summary>
    /// Subscribes to completed role assignments. Higher priority runs first; ties keep
    /// registration order. The returned token unsubscribes. All subscriptions die with
    /// the plugin instance on unload/reload.
    /// </summary>
    IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0);

    /// <summary>Subscribes to players being added (before authentication). Same lifetime/priority rules as <see cref="RoleChanged"/>.</summary>
    IDisposable PlayerAdded(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>Subscribes to players becoming ready (joined). Same rules as <see cref="PlayerAdded"/>.</summary>
    IDisposable PlayerJoined(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>Subscribes to players about to be removed. Same rules as <see cref="PlayerAdded"/>.</summary>
    IDisposable PlayerLeaving(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>
    /// Subscribes before damage commits, with staged mutation rules: handlers of one
    /// plugin share one args instance in priority order; invalid or throwing handlers
    /// discard their own changes. Accepted cancellation remains sticky.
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

    /// <summary>Subscribes before a connection is registered; staged cancel rules like <see cref="BeforeDamage"/>.</summary>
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
    ItemUseSubscriptions ItemUse { get; }

    /// <summary>Subscribes after a firearm shot commits. Informational only.</summary>
    IDisposable ShotFired(Action<ShotFiredEvent> handler, int priority = 0);

    /// <summary>Subscribes after a firearm's attachment code changes. Informational only.</summary>
    IDisposable AttachmentChanged(Action<AttachmentChangedEvent> handler, int priority = 0);

    /// <summary>Typed firearm reload/unload subscriptions owned by this plugin generation.</summary>
    ReloadSubscriptions Reload { get; }

    /// <summary>Subscribes after a door interaction toggles the door. Informational only.</summary>
    IDisposable DoorInteracted(Action<DoorInteractedEvent> handler, int priority = 0);

    /// <summary>Subscribes after an elevator is used successfully. Informational only.</summary>
    IDisposable ElevatorUsed(Action<ElevatorUsedEvent> handler, int priority = 0);

    /// <summary>Subscribes after a locker chamber toggles. Informational only.</summary>
    IDisposable LockerToggled(Action<LockerToggledEvent> handler, int priority = 0);

    /// <summary>Subscribes when a round starts (after assignment). Informational only.</summary>
    IDisposable RoundStarted(Action<RoundStartedEvent> handler, int priority = 0);
    /// <summary>Observes the first lobby entry for a committed live scene. No replay or cancellation.</summary>
    IDisposable WaitingForPlayersEntered(Action<WaitingForPlayersEnteredEvent> handler, int priority = 0);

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
    IDisposable AudioLogPlaybackStarted(Action<AudioLogPlaybackStartedEvent> handler, int priority = 0);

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
