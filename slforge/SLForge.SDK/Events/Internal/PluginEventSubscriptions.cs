namespace SLForge.SDK.Events;

internal sealed class PluginEventSubscriptions : IPluginEvents
{
    private readonly List<IGenerationEventChannel> ownedChannels = [];
    private readonly Action publishInterest;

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
        PlayerHealedChannel = CreateChannel<PlayerHealedEvent>(publishInterest);
        EffectStateChangedChannel = CreateChannel<EffectStateChangedEvent>(publishInterest);
        connectionOpeningHandlers = CreateChannel<ConnectionOpeningEvent>();
        ConnectionOpenedChannel = CreateChannel<ConnectionEvent>();
        ConnectionClosedChannel = CreateChannel<ConnectionEvent>();
        ItemPickedUpChannel = CreateChannel<ItemPickedUpEvent>(publishInterest);
        ItemDroppedChannel = CreateChannel<ItemDroppedEvent>(publishInterest);
        ItemSelectedChannel = CreateChannel<ItemSelectedEvent>(publishInterest);
        ItemRemovedChannel = CreateChannel<ItemRemovedEvent>(publishInterest);
        ItemUse = new ItemUseSubscriptions(
            CreateChannel<ItemUseStartedEvent>(publishInterest),
            CreateChannel<ItemUseActivatedEvent>(publishInterest),
            CreateChannel<ItemUseCompletedEvent>(publishInterest),
            CreateChannel<ItemUseCancelledEvent>(publishInterest));
        ShotFiredChannel = CreateChannel<ShotFiredEvent>(publishInterest);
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
        FirearmAdsChangedChannel = CreateChannel<FirearmAdsChangedEvent>();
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

    private EventChannel<T> CreateChannel<T>(Action? onChanged = null)
    {
        var channel = new EventChannel<T>(onChanged);
        ownedChannels.Add(channel);
        return channel;
    }

    internal void Clear()
    {
        // Interest observers see each cleared snapshot before the next channel retires.
        foreach (var channel in ownedChannels)
            channel.Clear();
    }
}
