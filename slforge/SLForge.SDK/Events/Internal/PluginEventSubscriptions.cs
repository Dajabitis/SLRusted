namespace SLForge.SDK.Events;

internal sealed class PluginEventSubscriptions : IPluginEvents
{
    internal PluginActions Actions { get; }
    internal PluginNewcomers Newcomers { get; }
    internal PluginPermissionNews PermissionNews { get; }
    private bool isCleared;

    private readonly List<IGenerationEventChannel> ownedChannels = [];
    private readonly Action publishInterest;
    private readonly Action<string, Exception>? reportError;

    internal EventChannel<Scp914ItemOutcomeEvent> Scp914ItemOutcomeChannel { get; }

    internal EventChannel<FirearmAdsChangedEvent> FirearmAdsChangedChannel { get; }

    internal EventChannel<Scp049ResurrectionCompletedEvent> Scp049ResurrectionCompletedChannel { get; }

    internal EventChannel<RoleChangedEvent> RoleChangedChannel { get; }
    internal readonly EventChannel<PlayerEvent> playerAdded;
    internal readonly EventChannel<PlayerEvent> playerJoined;
    internal readonly EventChannel<PlayerEvent> playerLeaving;
    internal readonly EventChannel<BeforeDamageEvent> damageHandlers;
    internal readonly EventChannel<BeforeRoleChangeEvent> roleChangeHandlers;
    internal EventChannel<PlayerDiedEvent> PlayerDiedChannel { get; }
    internal EventChannel<PlayerHealedEvent> PlayerHealedChannel { get; }
    internal EventChannel<EffectStateChangedEvent> EffectStateChangedChannel { get; }
    internal readonly EventChannel<ConnectionOpeningEvent> connectionOpeningHandlers;
    internal EventChannel<ConnectionEvent> ConnectionOpenedChannel { get; }
    internal EventChannel<ConnectionEvent> ConnectionClosedChannel { get; }
    internal EventChannel<ItemPickedUpEvent> ItemPickedUpChannel { get; }
    internal EventChannel<ItemDroppedEvent> ItemDroppedChannel { get; }
    internal EventChannel<ItemSelectedEvent> ItemSelectedChannel { get; }
    internal EventChannel<ItemRemovedEvent> ItemRemovedChannel { get; }
    internal ItemUseChannels ItemUse { get; }
    internal EventChannel<ShotFiredEvent> ShotFiredChannel { get; }
    internal EventChannel<AttachmentChangedEvent> AttachmentChangedChannel { get; }
    internal ReloadChannels Reload { get; }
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
    internal readonly EventChannel<BeforeCustomEffectAppliedEvent> beforeCustomEffectAppliedHandlers;
    internal EventChannel<CustomEffectAppliedEvent> CustomEffectAppliedChannel { get; }
    internal EventChannel<CustomEffectRemovedEvent> CustomEffectRemovedChannel { get; }
    internal EventChannel<CustomEffectTickedEvent> CustomEffectTickedChannel { get; }

    /// <summary>Notified (outside any channel gate) whenever interest-gated subscription state changes.</summary>
    internal Action? DamageInterestChanged;

    public PlayerSubscriptions Player { get; }
    public InventorySubscriptions Inventory { get; }
    public FirearmSubscriptions Firearm { get; }
    public ServerSubscriptions Server { get; }
    public FacilitySubscriptions Facility { get; }
    public ScpSubscriptions Scp { get; }
    public CommunicationSubscriptions Communication { get; }
    public EffectSubscriptions Effect { get; }

    internal PluginEventSubscriptions(Action<Action> defer, Action<string, Exception>? reportError = null)
    {
        this.reportError = reportError;
        Actions = new(name => new ActionChannels(this, name), defer, reportError);
        Newcomers = new(changed => CreateChannel<PlayerAuthenticatingEvent>("Authenticating", changed),
            error => reportError?.Invoke("Authenticating", error));
        PermissionNews = new(changed => CreateChannel<PermissionsChangedEvent>("PermissionsChanged", changed),
            error => reportError?.Invoke("PermissionsChanged", error));
        Player = new(this, defer);
        Inventory = new(this);
        Firearm = new(this);
        Server = new(this);
        Facility = new(this);
        Scp = new(this);
        Communication = new(this);
        Effect = new(this);
        publishInterest = () => DamageInterestChanged?.Invoke();
        RoleChangedChannel = CreateChannel<RoleChangedEvent>("RoleChanged");
        playerAdded = CreateChannel<PlayerEvent>("Player");
        playerJoined = CreateChannel<PlayerEvent>("Player");
        playerLeaving = CreateChannel<PlayerEvent>("Player");
        damageHandlers = CreateChannel<BeforeDamageEvent>("BeforeDamage", publishInterest);
        roleChangeHandlers = CreateChannel<BeforeRoleChangeEvent>("BeforeRoleChange", publishInterest);
        PlayerDiedChannel = CreateChannel<PlayerDiedEvent>("PlayerDied", publishInterest);
        PlayerHealedChannel = CreateChannel<PlayerHealedEvent>("PlayerHealed", publishInterest);
        EffectStateChangedChannel = CreateChannel<EffectStateChangedEvent>("EffectStateChanged", publishInterest);
        connectionOpeningHandlers = CreateChannel<ConnectionOpeningEvent>("ConnectionOpening");
        ConnectionOpenedChannel = CreateChannel<ConnectionEvent>("ConnectionOpened");
        ConnectionClosedChannel = CreateChannel<ConnectionEvent>("ConnectionClosed");
        ItemPickedUpChannel = CreateChannel<ItemPickedUpEvent>("ItemPickedUp", publishInterest);
        ItemDroppedChannel = CreateChannel<ItemDroppedEvent>("ItemDropped", publishInterest);
        ItemSelectedChannel = CreateChannel<ItemSelectedEvent>("ItemSelected", publishInterest);
        ItemRemovedChannel = CreateChannel<ItemRemovedEvent>("ItemRemoved", publishInterest);
        ItemUse = new ItemUseChannels(
            CreateChannel<ItemUseStartedEvent>("ItemUseStarted", publishInterest),
            CreateChannel<ItemUseActivatedEvent>("ItemUseActivated", publishInterest),
            CreateChannel<ItemUseCompletedEvent>("ItemUseCompleted", publishInterest),
            CreateChannel<ItemUseCancelledEvent>("ItemUseCancelled", publishInterest));
        ShotFiredChannel = CreateChannel<ShotFiredEvent>("ShotFired", publishInterest);
        AttachmentChangedChannel = CreateChannel<AttachmentChangedEvent>("AttachmentChanged", publishInterest);
        Reload = new ReloadChannels(
            CreateChannel<ReloadStartedEvent>("ReloadStarted", publishInterest),
            CreateChannel<ReloadCompletedEvent>("ReloadCompleted", publishInterest),
            CreateChannel<ReloadCancelledEvent>("ReloadCancelled", publishInterest));
        DoorInteractedChannel = CreateChannel<DoorInteractedEvent>("DoorInteracted", publishInterest);
        ElevatorUsedChannel = CreateChannel<ElevatorUsedEvent>("ElevatorUsed", publishInterest);
        LockerToggledChannel = CreateChannel<LockerToggledEvent>("LockerToggled", publishInterest);
        RoundStartedChannel = CreateChannel<RoundStartedEvent>("RoundStarted", publishInterest);
        WaitingForPlayersEnteredChannel = CreateChannel<WaitingForPlayersEnteredEvent>("WaitingForPlayersEntered");
        RoundEndedChannel = CreateChannel<RoundEndedEvent>("RoundEnded", publishInterest);
        WaveSpawnedChannel = CreateChannel<WaveSpawnedEvent>("WaveSpawned", publishInterest);
        WarheadStartedChannel = CreateChannel<WarheadStartedEvent>("WarheadStarted", publishInterest);
        WarheadDetonatedChannel = CreateChannel<WarheadDetonatedEvent>("WarheadDetonated", publishInterest);
        AbilityUsedChannel = CreateChannel<AbilityUsedEvent>("AbilityUsed", publishInterest);
        GeneratorStartedChannel = CreateChannel<GeneratorStartedEvent>("GeneratorStarted", publishInterest);
        GeneratorEngagedChannel = CreateChannel<GeneratorEngagedEvent>("GeneratorEngaged", publishInterest);
        TeslaShockedChannel = CreateChannel<TeslaShockedEvent>("TeslaShocked", publishInterest);
        DecontaminationPhaseChangedChannel = CreateChannel<DecontaminationPhaseChangedEvent>("DecontaminationPhaseChanged", publishInterest);
        PlayerEscapedChannel = CreateChannel<PlayerEscapedEvent>("PlayerEscaped", publishInterest);
        PlayerTeleportedChannel = CreateChannel<PlayerTeleportedEvent>("PlayerTeleported", publishInterest);
        AdminToyInteractedChannel = CreateChannel<AdminToyInteractedEvent>("AdminToyInteracted", publishInterest);
        AudioLogPlaybackStartedChannel = CreateChannel<AudioLogPlaybackStartedEvent>("AudioLogPlaybackStarted");
        LandlineUsedChannel = CreateChannel<LandlineUsedEvent>("LandlineUsed", publishInterest);
        PocketDimensionCapturedChannel = CreateChannel<PocketDimensionCapturedEvent>("PocketDimensionCaptured", publishInterest);
        PocketDimensionEscapedChannel = CreateChannel<PocketDimensionEscapedEvent>("PocketDimensionEscaped", publishInterest);
        PocketDimensionFailedChannel = CreateChannel<PocketDimensionFailedEvent>("PocketDimensionFailed", publishInterest);
        IntercomUsageStartedChannel = CreateChannel<IntercomUsageStartedEvent>("IntercomUsageStarted", publishInterest);
        IntercomUsageEndedChannel = CreateChannel<IntercomUsageEndedEvent>("IntercomUsageEnded", publishInterest);
        Scp914ActivatedChannel = CreateChannel<Scp914ActivatedEvent>("Scp914Activated", publishInterest);
        ThrowableThrownChannel = CreateChannel<ThrowableThrownEvent>("ThrowableThrown", publishInterest);
        WarheadCancelledChannel = CreateChannel<WarheadCancelledEvent>("WarheadCancelled", publishInterest);
        PlayerHandcuffedChannel = CreateChannel<PlayerHandcuffedEvent>("PlayerHandcuffed", publishInterest);
        PlayerHandcuffsRemovedChannel = CreateChannel<PlayerHandcuffsRemovedEvent>("PlayerHandcuffsRemoved", publishInterest);
        CassieAnnouncementQueuedChannel = CreateChannel<CassieAnnouncementQueuedEvent>("CassieAnnouncementQueued", publishInterest);
        SpectatingTargetChangedChannel = CreateChannel<SpectatingTargetChangedEvent>("SpectatingTargetChanged", publishInterest);
        RadioToggledChannel = CreateChannel<RadioToggledEvent>("RadioToggled", publishInterest);
        WarheadLeverToggledChannel = CreateChannel<WarheadLeverToggledEvent>("WarheadLeverToggled", publishInterest);
        GeneratorUnlockedChannel = CreateChannel<GeneratorUnlockedEvent>("GeneratorUnlocked", publishInterest);
        GeneratorDoorToggledChannel = CreateChannel<GeneratorDoorToggledEvent>("GeneratorDoorToggled", publishInterest);
        GeneratorActivationStoppedChannel = CreateChannel<GeneratorActivationStoppedEvent>("GeneratorActivationStopped", publishInterest);
        VoiceChannelChangedChannel = CreateChannel<VoiceChannelChangedEvent>("VoiceChannelChanged", publishInterest);
        MuteFlagsChangedChannel = CreateChannel<MuteFlagsChangedEvent>("MuteFlagsChanged", publishInterest);
        RoundRestartRequestedChannel = CreateChannel<RoundRestartRequestedEvent>("RoundRestartRequested", publishInterest);
        RoundRestartedChannel = CreateChannel<RoundRestartedEvent>("RoundRestarted", publishInterest);
        Scp914KnobChangedChannel = CreateChannel<Scp914KnobChangedEvent>("Scp914KnobChanged", publishInterest);
        GrenadeExplodedChannel = CreateChannel<GrenadeExplodedEvent>("GrenadeExploded", publishInterest);
        JailbirdAttackedChannel = CreateChannel<JailbirdAttackedEvent>("JailbirdAttacked", publishInterest);
        JailbirdExplodedChannel = CreateChannel<JailbirdExplodedEvent>("JailbirdExploded", publishInterest);
        Scp914CycleCompletedChannel = CreateChannel<Scp914CycleCompletedEvent>("Scp914CycleCompleted", publishInterest);
        WarheadPanelUnlockedChannel = CreateChannel<WarheadPanelUnlockedEvent>("WarheadPanelUnlocked", publishInterest);
        VoiceStartedTransmittingChannel = CreateChannel<VoiceStartedTransmittingEvent>("VoiceStartedTransmitting", publishInterest);
        DryFiredChannel = CreateChannel<DryFiredEvent>("DryFired", publishInterest);
        MicroHidExplodedChannel = CreateChannel<MicroHidExplodedEvent>("MicroHidExploded", publishInterest);
        MicroHidWindDownChannel = CreateChannel<MicroHidWindDownEvent>("MicroHidWindDown", publishInterest);
        beforeCustomEffectAppliedHandlers = CreateChannel<BeforeCustomEffectAppliedEvent>("BeforeCustomEffectApplied", publishInterest);
        CustomEffectAppliedChannel = CreateChannel<CustomEffectAppliedEvent>("CustomEffectApplied", publishInterest);
        CustomEffectRemovedChannel = CreateChannel<CustomEffectRemovedEvent>("CustomEffectRemoved", publishInterest);
        CustomEffectTickedChannel = CreateChannel<CustomEffectTickedEvent>("CustomEffectTicked", publishInterest);
        Scp914ItemOutcomeChannel = CreateChannel<Scp914ItemOutcomeEvent>("Scp914ItemOutcome");
        FirearmAdsChangedChannel = CreateChannel<FirearmAdsChangedEvent>("FirearmAdsChanged");
        Scp049ResurrectionCompletedChannel = CreateChannel<Scp049ResurrectionCompletedEvent>("Scp049ResurrectionCompleted");
    }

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

    private EventChannel<T> CreateChannel<T>(string name, Action? onChanged = null)
    {
        var channel = new EventChannel<T>(onChanged, name, reportError);
        ownedChannels.Add(channel);
        // Hooks are made late, but a plugin that is gone cannot subscribe any more.
        if (isCleared) channel.Clear();
        return channel;
    }

    private sealed class ActionChannels(PluginEventSubscriptions owner, string name) : IActionChannels
    {
        public EventChannel<T> Create<T>(Action onChanged) => owner.CreateChannel<T>(name, onChanged);
    }

    internal void Clear()
    {
        // Interest observers see each cleared snapshot before the next channel retires.
        isCleared = true;
        foreach (var channel in ownedChannels.ToArray())
            channel.Clear();
    }
}
