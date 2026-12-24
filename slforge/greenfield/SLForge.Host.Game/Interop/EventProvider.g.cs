// Derived from wire.json; edit the contract, not this file.
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

internal static unsafe class EventProvider
{
    internal static Events Create() => new()
    {
        Bytes = (uint)sizeof(Events),
        Major = 1,
        ItemPickedUp = &GameIngress.ItemPickedUp,
        FirearmAdsChanged = &GameIngress.FirearmAdsChanged,
        PlayerHealed = &GameIngress.PlayerHealed,
        TrySealEmptyRoster = &GameIngress.TrySealEmptyRoster,
        BeforeDamage = null,
        ItemDropped = &GameIngress.ItemDropped,
        GeneratorStarted = &GameIngress.GeneratorStarted,
        GeneratorEngaged = &GameIngress.GeneratorEngaged,
        GeneratorUnlocked = &GameIngress.GeneratorUnlocked,
        GeneratorDoorToggled = &GameIngress.GeneratorDoorToggled,
        GeneratorActivationStopped = &GameIngress.GeneratorActivationStopped,
        DoorInteracted = &GameIngress.DoorInteracted,
        ElevatorUsed = &GameIngress.ElevatorUsed,
        LockerToggled = &GameIngress.LockerToggled,
        RoundStarted = &GameIngress.RoundStarted,
        RoundEnded = &GameIngress.RoundEnded,
        RoundRestarted = &GameIngress.RoundRestarted,
        PlayerAdded = &GameIngress.PlayerAdded,
        PlayerJoined = &GameIngress.PlayerJoined,
        Scp914Activated = &GameIngress.Scp914Activated,
        Scp914KnobChanged = &GameIngress.Scp914KnobChanged,
        Scp914CycleCompleted = &GameIngress.Scp914CycleCompleted,
        ItemUseStarted = &GameIngress.ItemUseStarted,
        ItemUseActivated = &GameIngress.ItemUseActivated,
        ItemUseCancelled = &GameIngress.ItemUseCancelled,
        ReloadStarted = &GameIngress.ReloadStarted,
        ReloadCompleted = &GameIngress.ReloadCompleted,
        ReloadCancelled = &GameIngress.ReloadCancelled,
        PocketDimensionCaptured = &GameIngress.PocketDimensionCaptured,
        PocketDimensionEscaped = &GameIngress.PocketDimensionEscaped,
        PocketDimensionFailed = &GameIngress.PocketDimensionFailed,
        ConnectionOpening = null,
        ItemSelected = &GameIngress.ItemSelected,
        ItemRemoved = &GameIngress.ItemRemoved,
        AttachmentChanged = &GameIngress.AttachmentChanged,
        ItemUseCompleted = &GameIngress.ItemUseCompleted,
        BeforeCustomEffectApplied = null,
        WarheadStarted = &GameIngress.WarheadStarted,
        WarheadDetonated = &GameIngress.WarheadDetonated,
        WarheadCancelled = &GameIngress.WarheadCancelled,
        WarheadLeverToggled = &GameIngress.WarheadLeverToggled,
        WarheadPanelUnlocked = &GameIngress.WarheadPanelUnlocked,
        IntercomUsageStarted = &GameIngress.IntercomUsageStarted,
        IntercomUsageEnded = &GameIngress.IntercomUsageEnded,
        CustomEffectApplied = &GameIngress.CustomEffectApplied,
        CustomEffectRemoved = &GameIngress.CustomEffectRemoved,
        RoleChangeCompleted = &GameIngress.RoleChangeCompleted,
        PlayerDied = &GameIngress.PlayerDied,
        PlayerHandcuffed = &GameIngress.PlayerHandcuffed,
        PlayerHandcuffsRemoved = &GameIngress.PlayerHandcuffsRemoved,
        EffectStateChanged = &GameIngress.EffectStateChanged,
        ConnectionOpened = &GameIngress.ConnectionOpened,
        ConnectionClosed = &GameIngress.ConnectionClosed,
        PlayerLeaving = &GameIngress.PlayerLeaving,
        AbilityUsed = &GameIngress.AbilityUsed,
        TeslaShocked = &GameIngress.TeslaShocked,
        DecontaminationPhaseChanged = &GameIngress.DecontaminationPhaseChanged,
        PlayerEscaped = &GameIngress.PlayerEscaped,
        PlayerTeleported = &GameIngress.PlayerTeleported,
        WaveSpawned = &GameIngress.WaveSpawned,
        RoundRestartRequested = &GameIngress.RoundRestartRequested,
        WaitingForPlayersEntered = &GameIngress.WaitingForPlayersEntered,
        VoiceChannelChanged = &GameIngress.VoiceChannelChanged,
        MuteFlagsChanged = &GameIngress.MuteFlagsChanged,
        VoiceStartedTransmitting = &GameIngress.VoiceStartedTransmitting,
        ShotFired = &GameIngress.ShotFired,
        DryFired = &GameIngress.DryFired,
        ThrowableThrown = &GameIngress.ThrowableThrown,
        GrenadeExploded = &GameIngress.GrenadeExploded,
        LandlineUsed = &GameIngress.LandlineUsed,
        SpectatingTargetChanged = &GameIngress.SpectatingTargetChanged,
        BeforeRoleChange = null,
        JailbirdAttacked = &GameIngress.JailbirdAttacked,
        JailbirdExploded = &GameIngress.JailbirdExploded,
        MicroHidExploded = &GameIngress.MicroHidExploded,
        MicroHidWindDown = &GameIngress.MicroHidWindDown,
        CassieAnnouncementQueued = &GameIngress.CassieAnnouncementQueued,
        RadioToggled = &GameIngress.RadioToggled,
        Scp049ResurrectionCompleted = &GameIngress.Scp049ResurrectionCompleted,
        Scp914ItemOutcome = &GameIngress.Scp914ItemOutcome,
        AdminToyInteracted = &GameIngress.AdminToyInteracted,
        AudioLogPlaybackStarted = &GameIngress.AudioLogPlaybackStarted,
        CustomEffectTicked = &GameIngress.CustomEffectTicked,
        BeforeDamageWithId = null,
        AfterDamage = &GameIngress.AfterDamage,
    };

    internal static nuint OfferCustomEffectTick(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 672) return 672;
        events.CustomEffectTicked = null;
        return 0;
    }

    internal static nuint OfferFacilityPropsPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 664) return 664;
        events.AdminToyInteracted = null;
        events.AudioLogPlaybackStarted = null;
        return 0;
    }

    internal static nuint OfferScp049ResurrectionPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 640) return 640;
        events.Scp049ResurrectionCompleted = null;
        return 0;
    }

    internal static nuint OfferScp914ItemOutcome(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 648) return 648;
        events.Scp914ItemOutcome = null;
        return 0;
    }

    internal static nuint OfferCassieRadioPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 632) return 632;
        events.CassieAnnouncementQueued = null;
        events.RadioToggled = null;
        return 0;
    }

    internal static nuint OfferStockItemPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 616) return 616;
        events.JailbirdAttacked = null;
        events.JailbirdExploded = null;
        events.MicroHidExploded = null;
        events.MicroHidWindDown = null;
        return 0;
    }

    internal static nuint OfferFirearmFirePost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 544) return 544;
        events.ShotFired = null;
        events.DryFired = null;
        return 0;
    }

    internal static nuint OfferThrownGrenadePost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 560) return 560;
        events.ThrowableThrown = null;
        events.GrenadeExploded = null;
        return 0;
    }

    internal static nuint OfferLocalObservationsPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 576) return 576;
        events.LandlineUsed = null;
        events.SpectatingTargetChanged = null;
        return 0;
    }

    internal static nuint OfferVoiceObservations(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 528) return 528;
        events.VoiceChannelChanged = null;
        events.MuteFlagsChanged = null;
        events.VoiceStartedTransmitting = null;
        return 0;
    }

    internal static nuint OfferRoundObservations(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 504) return 504;
        events.WaveSpawned = null;
        events.RoundRestartRequested = null;
        events.WaitingForPlayersEntered = null;
        return 0;
    }

    internal static nuint OfferPlayerTransitions(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 480) return 480;
        events.PlayerEscaped = null;
        events.PlayerTeleported = null;
        return 0;
    }

    internal static nuint OfferSessionObservations(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 464) return 464;
        events.AbilityUsed = null;
        events.TeslaShocked = null;
        events.DecontaminationPhaseChanged = null;
        return 0;
    }

    internal static nuint OfferPlayerLeaving(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 440) return 440;
        events.PlayerLeaving = null;
        return 0;
    }

    internal static nuint OfferConnectionStatePost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 432) return 432;
        events.ConnectionOpened = null;
        events.ConnectionClosed = null;
        return 0;
    }

    internal static nuint OfferStockEffectState(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 416) return 416;
        events.EffectStateChanged = null;
        return 0;
    }

    internal static nuint OfferHandcuffPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 408) return 408;
        events.PlayerHandcuffed = null;
        events.PlayerHandcuffsRemoved = null;
        return 0;
    }

    internal static nuint OfferPlayerOutcomePost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 392) return 392;
        events.RoleChangeCompleted = null;
        events.PlayerDied = null;
        return 0;
    }

    internal static nuint OfferCustomEffectPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 376) return 376;
        events.CustomEffectApplied = null;
        events.CustomEffectRemoved = null;
        return 0;
    }

    internal static nuint OfferGenerator(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 96) return 96;
        events.GeneratorStarted = null;
        events.GeneratorEngaged = null;
        events.GeneratorUnlocked = null;
        events.GeneratorDoorToggled = null;
        events.GeneratorActivationStopped = null;
        return 0;
    }

    internal static nuint OfferFacility(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 120) return 120;
        events.DoorInteracted = null;
        events.ElevatorUsed = null;
        events.LockerToggled = null;
        return 0;
    }

    internal static nuint OfferRound(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 144) return 144;
        events.RoundStarted = null;
        events.RoundEnded = null;
        events.RoundRestarted = null;
        return 0;
    }

    internal static nuint OfferArrival(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 160) return 160;
        events.PlayerAdded = null;
        events.PlayerJoined = null;
        return 0;
    }

    internal static nuint OfferIntercomPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 360) return 360;
        events.IntercomUsageStarted = null;
        events.IntercomUsageEnded = null;
        return 0;
    }

    internal static nuint OfferWarheadPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 344) return 344;
        events.WarheadStarted = null;
        events.WarheadDetonated = null;
        events.WarheadCancelled = null;
        events.WarheadLeverToggled = null;
        events.WarheadPanelUnlocked = null;
        return 0;
    }

    internal static nuint OfferItemUseCompleted(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 296) return 296;
        events.ItemUseCompleted = null;
        return 0;
    }

    internal static nuint OfferInventoryStatePost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 288) return 288;
        events.ItemSelected = null;
        events.ItemRemoved = null;
        events.AttachmentChanged = null;
        return 0;
    }

    internal static nuint OfferPocketPost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 256) return 256;
        events.PocketDimensionCaptured = null;
        events.PocketDimensionEscaped = null;
        events.PocketDimensionFailed = null;
        return 0;
    }

    internal static nuint OfferItemLifecyclePost(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 232) return 232;
        events.ItemUseStarted = null;
        events.ItemUseActivated = null;
        events.ItemUseCancelled = null;
        events.ReloadStarted = null;
        events.ReloadCompleted = null;
        events.ReloadCancelled = null;
        return 0;
    }

    internal static nuint OfferScp914Post(ref Events events, bool enabled, nuint capacity)
    {
        if (enabled && capacity >= 184) return 184;
        events.Scp914Activated = null;
        events.Scp914KnobChanged = null;
        events.Scp914CycleCompleted = null;
        return 0;
    }
}
