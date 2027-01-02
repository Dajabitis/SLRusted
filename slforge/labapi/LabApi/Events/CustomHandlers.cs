using System.Reflection;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Arguments.ObjectiveEvents;
using LabApi.Events.Arguments.ScpEvents;
using LabApi.Events.Arguments.Scp0492Events;
using LabApi.Events.Arguments.Scp049Events;
using LabApi.Events.Arguments.Scp096Events;
using LabApi.Events.Arguments.Scp079Events;
using LabApi.Events.Arguments.Scp106Events;
using LabApi.Events.Arguments.Scp173Events;
using LabApi.Events.Arguments.Scp939Events;
using LabApi.Events.Arguments.Scp3114Events;
using LabApi.Events.Arguments.Scp914Events;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Arguments.WarheadEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Console;

namespace LabApi.Events.CustomHandlers;

/// <summary>A plugin's class overrides the methods of the events it wants.</summary>
public abstract class CustomEventsHandler
{
    internal List<(IHandlers Event, Delegate Handler)> Registered { get; } = [];

    public virtual void OnPlayerJoined(PlayerJoinedEventArgs ev) { }
    public virtual void OnPlayerLeft(PlayerLeftEventArgs ev) { }
    public virtual void OnPlayerChangedRole(PlayerChangedRoleEventArgs ev) { }
    public virtual void OnPlayerSpawned(PlayerSpawnedEventArgs ev) { }
    public virtual void OnPlayerInteractingDoor(PlayerInteractingDoorEventArgs ev) { }
    public virtual void OnPlayerInteractingLocker(PlayerInteractingLockerEventArgs ev) { }
    public virtual void OnPlayerUnlockingGenerator(PlayerUnlockingGeneratorEventArgs ev) { }
    public virtual void OnPlayerUnlockingWarheadButton(PlayerUnlockingWarheadButtonEventArgs ev) { }
    public virtual void OnPlayerEscaping(PlayerEscapingEventArgs ev) { }
    public virtual void OnPlayerEscaped(PlayerEscapedEventArgs ev) { }
    public virtual void OnPlayerHurting(PlayerHurtingEventArgs ev) { }
    public virtual void OnPlayerHurt(PlayerHurtEventArgs ev) { }
    public virtual void OnPlayerUpdatingEffect(PlayerEffectUpdatingEventArgs ev) { }
    public virtual void OnPlayerFlippingCoin(PlayerFlippingCoinEventArgs ev) { }
    public virtual void OnPlayerPickingUpItem(PlayerPickingUpItemEventArgs ev) { }
    public virtual void OnPlayerChangingItem(PlayerChangingItemEventArgs ev) { }
    public virtual void OnPlayerChangedItem(PlayerChangedItemEventArgs ev) { }
    public virtual void OnPlayerUsingItem(PlayerUsingItemEventArgs ev) { }
    public virtual void OnPlayerUsedItem(PlayerUsedItemEventArgs ev) { }
    public virtual void OnPlayerDying(PlayerDyingEventArgs ev) { }
    public virtual void OnPlayerDeath(PlayerDeathEventArgs ev) { }
    public virtual void OnPlayerChangingRole(PlayerChangingRoleEventArgs ev) { }
    public virtual void OnPlayerUpdatedEffect(PlayerEffectUpdatedEventArgs ev) { }
    public virtual void OnPlayerCuffing(PlayerCuffingEventArgs ev) { }
    public virtual void OnPlayerCuffed(PlayerCuffedEventArgs ev) { }
    public virtual void OnPlayerUncuffing(PlayerUncuffingEventArgs ev) { }
    public virtual void OnPlayerUncuffed(PlayerUncuffedEventArgs ev) { }
    public virtual void OnPlayerDroppingItem(PlayerDroppingItemEventArgs ev) { }
    public virtual void OnPlayerDroppedItem(PlayerDroppedItemEventArgs ev) { }
    public virtual void OnPlayerPickedUpItem(PlayerPickedUpItemEventArgs ev) { }
    public virtual void OnPlayerThrowingProjectile(PlayerThrowingProjectileEventArgs ev) { }
    public virtual void OnPlayerThrewProjectile(PlayerThrewProjectileEventArgs ev) { }
    public virtual void OnPlayerShootingWeapon(PlayerShootingWeaponEventArgs ev) { }
    public virtual void OnPlayerShotWeapon(PlayerShotWeaponEventArgs ev) { }
    public virtual void OnPlayerDryFiredWeapon(PlayerDryFiredWeaponEventArgs ev) { }
    public virtual void OnPlayerReloadingWeapon(PlayerReloadingWeaponEventArgs ev) { }
    public virtual void OnPlayerReloadedWeapon(PlayerReloadedWeaponEventArgs ev) { }
    public virtual void OnPlayerUnloadingWeapon(PlayerUnloadingWeaponEventArgs ev) { }
    public virtual void OnPlayerUnloadedWeapon(PlayerUnloadedWeaponEventArgs ev) { }
    public virtual void OnPlayerCancelledUsingItem(PlayerCancelledUsingItemEventArgs ev) { }
    public virtual void OnPlayerToggledRadio(PlayerToggledRadioEventArgs ev) { }
    public virtual void OnPlayerEnteringPocketDimension(PlayerEnteringPocketDimensionEventArgs ev) { }
    public virtual void OnPlayerEnteredPocketDimension(PlayerEnteredPocketDimensionEventArgs ev) { }
    public virtual void OnPlayerLeftPocketDimension(PlayerLeftPocketDimensionEventArgs ev) { }
    public virtual void OnPlayerTriggeringTesla(PlayerTriggeringTeslaEventArgs ev) { }
    public virtual void OnPlayerTriggeredTesla(PlayerTriggeredTeslaEventArgs ev) { }
    public virtual void OnPlayerInteractingScp330(PlayerInteractingScp330EventArgs ev) { }
    public virtual void OnPlayerInteractedDoor(PlayerInteractedDoorEventArgs ev) { }
    public virtual void OnPlayerInteractedElevator(PlayerInteractedElevatorEventArgs ev) { }
    public virtual void OnPlayerInteractedLocker(PlayerInteractedLockerEventArgs ev) { }
    public virtual void OnPlayerOpenedGenerator(PlayerOpenedGeneratorEventArgs ev) { }
    public virtual void OnPlayerClosedGenerator(PlayerClosedGeneratorEventArgs ev) { }
    public virtual void OnPlayerActivatedGenerator(PlayerActivatedGeneratorEventArgs ev) { }
    public virtual void OnPlayerDeactivatedGenerator(PlayerDeactivatedGeneratorEventArgs ev) { }
    public virtual void OnPlayerUnlockedGenerator(PlayerUnlockedGeneratorEventArgs ev) { }
    public virtual void OnPlayerUnlockedWarheadButton(PlayerUnlockedWarheadButtonEventArgs ev) { }
    public virtual void OnPlayerInteractedWarheadLever(PlayerInteractedWarheadLeverEventArgs ev) { }
    public virtual void OnPlayerChangedSpectator(PlayerChangedSpectatorEventArgs ev) { }
    public virtual void OnPlayerSpawnedRagdoll(PlayerSpawnedRagdollEventArgs ev) { }
    public virtual void OnPlayerRoomChanged(PlayerRoomChangedEventArgs ev) { }
    public virtual void OnPlayerZoneChanged(PlayerZoneChangedEventArgs ev) { }
    public virtual void OnPlayerDroppingAmmo(PlayerDroppingAmmoEventArgs ev) { }
    public virtual void OnPlayerDroppedAmmo(PlayerDroppedAmmoEventArgs ev) { }
    public virtual void OnPlayerSearchingPickup(PlayerSearchingPickupEventArgs ev) { }
    public virtual void OnPlayerSearchedPickup(PlayerSearchedPickupEventArgs ev) { }
    public virtual void OnPlayerSearchingAmmo(PlayerSearchingAmmoEventArgs ev) { }
    public virtual void OnPlayerSearchedAmmo(PlayerSearchedAmmoEventArgs ev) { }
    public virtual void OnPlayerSearchingArmor(PlayerSearchingArmorEventArgs ev) { }
    public virtual void OnPlayerSearchedArmor(PlayerSearchedArmorEventArgs ev) { }
    public virtual void OnPlayerPickingUpAmmo(PlayerPickingUpAmmoEventArgs ev) { }
    public virtual void OnPlayerPickedUpAmmo(PlayerPickedUpAmmoEventArgs ev) { }
    public virtual void OnPlayerPickingUpArmor(PlayerPickingUpArmorEventArgs ev) { }
    public virtual void OnPlayerPickedUpArmor(PlayerPickedUpArmorEventArgs ev) { }
    public virtual void OnPlayerPickingUpScp330(PlayerPickingUpScp330EventArgs ev) { }
    public virtual void OnPlayerPickedUpScp330(PlayerPickedUpScp330EventArgs ev) { }
    public virtual void OnPlayerTogglingRadio(PlayerTogglingRadioEventArgs ev) { }
    public virtual void OnPlayerChangingRadioRange(PlayerChangingRadioRangeEventArgs ev) { }
    public virtual void OnPlayerChangedRadioRange(PlayerChangedRadioRangeEventArgs ev) { }
    public virtual void OnPlayerTogglingFlashlight(PlayerTogglingFlashlightEventArgs ev) { }
    public virtual void OnPlayerToggledFlashlight(PlayerToggledFlashlightEventArgs ev) { }
    public virtual void OnPlayerTogglingWeaponFlashlight(PlayerTogglingWeaponFlashlightEventArgs ev) { }
    public virtual void OnPlayerToggledWeaponFlashlight(PlayerToggledWeaponFlashlightEventArgs ev) { }
    public virtual void OnPlayerChangingAttachments(PlayerChangingAttachmentsEventArgs ev) { }
    public virtual void OnPlayerChangedAttachments(PlayerChangedAttachmentsEventArgs ev) { }
    public virtual void OnPlayerDryFiringWeapon(PlayerDryFiringWeaponEventArgs ev) { }
    public virtual void OnPlayerInteractingElevator(PlayerInteractingElevatorEventArgs ev) { }
    public virtual void OnPlayerInteractingGenerator(PlayerInteractingGeneratorEventArgs ev) { }
    public virtual void OnPlayerInteractedGenerator(PlayerInteractedGeneratorEventArgs ev) { }
    public virtual void OnPlayerOpeningGenerator(PlayerOpeningGeneratorEventArgs ev) { }
    public virtual void OnPlayerClosingGenerator(PlayerClosingGeneratorEventArgs ev) { }
    public virtual void OnPlayerActivatingGenerator(PlayerActivatingGeneratorEventArgs ev) { }
    public virtual void OnPlayerDeactivatingGenerator(PlayerDeactivatingGeneratorEventArgs ev) { }
    public virtual void OnPlayerInteractingWarheadLever(PlayerInteractingWarheadLeverEventArgs ev) { }
    public virtual void OnPlayerTogglingNoclip(PlayerTogglingNoclipEventArgs ev) { }
    public virtual void OnPlayerToggledNoclip(PlayerToggledNoclipEventArgs ev) { }
    public virtual void OnPlayerSpawning(PlayerSpawningEventArgs ev) { }
    public virtual void OnPlayerReceivingLoadout(PlayerReceivingLoadoutEventArgs ev) { }
    public virtual void OnPlayerReceivedLoadout(PlayerReceivedLoadoutEventArgs ev) { }
    public virtual void OnPlayerReportingPlayer(PlayerReportingPlayerEventArgs ev) { }
    public virtual void OnPlayerReportedPlayer(PlayerReportedPlayerEventArgs ev) { }
    public virtual void OnPlayerReportingCheater(PlayerReportingCheaterEventArgs ev) { }
    public virtual void OnPlayerReportedCheater(PlayerReportedCheaterEventArgs ev) { }
    public virtual void OnPlayerKicking(PlayerKickingEventArgs ev) { }
    public virtual void OnPlayerKicked(PlayerKickedEventArgs ev) { }
    public virtual void OnPlayerBanning(PlayerBanningEventArgs ev) { }
    public virtual void OnPlayerBanned(PlayerBannedEventArgs ev) { }
    public virtual void OnPlayerMuting(PlayerMutingEventArgs ev) { }
    public virtual void OnPlayerMuted(PlayerMutedEventArgs ev) { }
    public virtual void OnPlayerUnmuting(PlayerUnmutingEventArgs ev) { }
    public virtual void OnPlayerUnmuted(PlayerUnmutedEventArgs ev) { }

    public virtual void OnServerWaitingForPlayers() { }
    public virtual void OnServerRoundStarted() { }
    public virtual void OnServerRoundRestarted() { }
    public virtual void OnServerRoundEnded(RoundEndedEventArgs ev) { }
    public virtual void OnServerWaveRespawned(WaveRespawnedEventArgs ev) { }
    public virtual void OnServerProjectileExploding(ProjectileExplodingEventArgs ev) { }
    public virtual void OnServerRoundEnding(RoundEndingEventArgs ev) { }
    public virtual void OnServerWaveRespawning(WaveRespawningEventArgs ev) { }
    public virtual void OnServerProjectileExploded(ProjectileExplodedEventArgs ev) { }
    public virtual void OnServerLczDecontaminationAnnounced(LczDecontaminationAnnouncedEventArgs ev) { }
    public virtual void OnServerGeneratorActivated(GeneratorActivatedEventArgs ev) { }
    public virtual void OnServerCassiePlayingAnnouncement(CassiePlayingAnnouncementEventArgs ev) { }
    public virtual void OnServerCassiePlayedAnnouncement(CassiePlayedAnnouncementEventArgs ev) { }
    public virtual void OnServerLczDecontaminationStarted() { }

    public virtual void OnWarheadDetonated(WarheadDetonatedEventArgs ev) { }
    public virtual void OnWarheadStarting(WarheadStartingEventArgs ev) { }
    public virtual void OnWarheadStarted(WarheadStartedEventArgs ev) { }
    public virtual void OnWarheadStopping(WarheadStoppingEventArgs ev) { }
    public virtual void OnWarheadStopped(WarheadStoppedEventArgs ev) { }

    public virtual void OnScp049ResurrectedBody(Scp049ResurrectedBodyEventArgs ev) { }
    public virtual void OnScp049Attacking(Scp049AttackingEventArgs ev) { }
    public virtual void OnScp049Attacked(Scp049AttackedEventArgs ev) { }
    public virtual void OnScp049UsingSense(Scp049UsingSenseEventArgs ev) { }
    public virtual void OnScp049UsedSense(Scp049UsedSenseEventArgs ev) { }
    public virtual void OnScp049UsingDoctorsCall(Scp049UsingDoctorsCallEventArgs ev) { }
    public virtual void OnScp049UsedDoctorsCall(Scp049UsedDoctorsCallEventArgs ev) { }

    public virtual void OnScp096AddingTarget(Scp096AddingTargetEventArgs ev) { }
    public virtual void OnScp096AddedTarget(Scp096AddedTargetEventArgs ev) { }
    public virtual void OnScp096Charging(Scp096ChargingEventArgs ev) { }
    public virtual void OnScp096Charged(Scp096ChargedEventArgs ev) { }
    public virtual void OnScp096PryingGate(Scp096PryingGateEventArgs ev) { }
    public virtual void OnScp096PriedGate(Scp096PriedGateEventArgs ev) { }
    public virtual void OnScp096TryingNotToCry(Scp096TryingNotToCryEventArgs ev) { }
    public virtual void OnScp096TriedNotToCry(Scp096TriedNotToCryEventArgs ev) { }

    public virtual void OnScp914Activated(Scp914ActivatedEventArgs ev) { }
    public virtual void OnScp914KnobChanged(Scp914KnobChangedEventArgs ev) { }
    public virtual void OnScp914Activating(Scp914ActivatingEventArgs ev) { }
    public virtual void OnScp914KnobChanging(Scp914KnobChangingEventArgs ev) { }

    public virtual void OnScp079ChangingCamera(Scp079ChangingCameraEventArgs ev) { }
    public virtual void OnScp079ChangedCamera(Scp079ChangedCameraEventArgs ev) { }
    public virtual void OnScp079BlackingOutRoom(Scp079BlackingOutRoomEventArgs ev) { }
    public virtual void OnScp079BlackedOutRoom(Scp079BlackedOutRoomEventArgs ev) { }
    public virtual void OnScp079BlackingOutZone(Scp079BlackingOutZoneEventArgs ev) { }
    public virtual void OnScp079BlackedOutZone(Scp079BlackedOutZoneEventArgs ev) { }
    public virtual void OnScp079LockingDownRoom(Scp079LockingDownRoomEventArgs ev) { }
    public virtual void OnScp079LockedDownRoom(Scp079LockedDownRoomEventArgs ev) { }
    public virtual void OnScp079LockingDoor(Scp079LockingDoorEventArgs ev) { }
    public virtual void OnScp079LockedDoor(Scp079LockedDoorEventArgs ev) { }
    public virtual void OnScp079UnlockingDoor(Scp079UnlockingDoorEventArgs ev) { }
    public virtual void OnScp079UnlockedDoor(Scp079UnlockedDoorEventArgs ev) { }
    public virtual void OnScp079UsingTesla(Scp079UsingTeslaEventArgs ev) { }
    public virtual void OnScp079UsedTesla(Scp079UsedTeslaEventArgs ev) { }

    public virtual void OnScp106Attacking(Scp106AttackingEventArgs ev) { }
    public virtual void OnScp106Attacked(Scp106AttackedEventArgs ev) { }
    public virtual void OnScp106ChangingStalkMode(Scp106ChangingStalkModeEventArgs ev) { }
    public virtual void OnScp106ChangedStalkMode(Scp106ChangedStalkModeEventArgs ev) { }
    public virtual void OnScp106UsingHunterAtlas(Scp106UsingHunterAtlasEventArgs ev) { }
    public virtual void OnScp106UsedHunterAtlas(Scp106UsedHunterAtlasEventArgs ev) { }

    public virtual void OnScp173BreakneckSpeedChanging(Scp173BreakneckSpeedChangingEventArgs ev) { }
    public virtual void OnScp173BreakneckSpeedChanged(Scp173BreakneckSpeedChangedEventArgs ev) { }
    public virtual void OnScp173CreatingTantrum(Scp173CreatingTantrumEventArgs ev) { }
    public virtual void OnScp173CreatedTantrum(Scp173CreatedTantrumEventArgs ev) { }
    public virtual void OnScp173Snapping(Scp173SnappingEventArgs ev) { }
    public virtual void OnScp173Snapped(Scp173SnappedEventArgs ev) { }
    public virtual void OnScp173Teleporting(Scp173TeleportingEventArgs ev) { }
    public virtual void OnScp173Teleported(Scp173TeleportedEventArgs ev) { }

    public virtual void OnScp939Attacking(Scp939AttackingEventArgs ev) { }
    public virtual void OnScp939Attacked(Scp939AttackedEventArgs ev) { }
    public virtual void OnScp939CreatingAmnesticCloud(Scp939CreatingAmnesticCloudEventArgs ev) { }
    public virtual void OnScp939CreatedAmnesticCloud(Scp939CreatedAmnesticCloudEventArgs ev) { }
    public virtual void OnScp939Lunging(Scp939LungingEventArgs ev) { }
    public virtual void OnScp939Lunged(Scp939LungedEventArgs ev) { }

    public virtual void OnScp3114Disguising(Scp3114DisguisingEventArgs ev) { }
    public virtual void OnScp3114Disguised(Scp3114DisguisedEventArgs ev) { }
    public virtual void OnScp3114Revealing(Scp3114RevealingEventArgs ev) { }
    public virtual void OnScp3114Revealed(Scp3114RevealedEventArgs ev) { }
    public virtual void OnScp3114StrangleStarting(Scp3114StrangleStartingEventArgs ev) { }
    public virtual void OnScp3114StrangleStarted(Scp3114StrangleStartedEventArgs ev) { }
    public virtual void OnScp3114StartDancing(Scp3114StartingDanceEventArgs ev) { }
    public virtual void OnScp3114Dance(Scp3114StartedDanceEventArgs ev) { }

    public virtual void OnPlayerAimedWeapon(PlayerAimedWeaponEventArgs ev) { }
    public virtual void OnPlayerInteractedToy(PlayerInteractedToyEventArgs ev) { }
    public virtual void OnPlayerSearchedToy(PlayerSearchedToyEventArgs ev) { }
    public virtual void OnPlayerChangedNickname(PlayerChangedNicknameEventArgs ev) { }
    public virtual void OnPlayerFlippedCoin(PlayerFlippedCoinEventArgs ev) { }
    public virtual void OnPlayerEnteredHazard(PlayerEnteredHazardEventArgs ev) { }
    public virtual void OnPlayerLeftHazard(PlayerLeftHazardEventArgs ev) { }
    public virtual void OnScpHumeShieldBroken(ScpHumeShieldBrokenEventArgs ev) { }
    public virtual void OnScp0492StartedConsumingCorpse(Scp0492StartedConsumingCorpseEventArgs ev) { }
    public virtual void OnScp0492ConsumedCorpse(Scp0492ConsumedCorpseEventArgs ev) { }
    public virtual void OnScp049SenseLostTarget(Scp049SenseLostTargetEventArgs ev) { }
    public virtual void OnScp049SenseKilledTarget(Scp049SenseKilledTargetEventArgs ev) { }
    public virtual void OnScp079AuxChanged(Scp079AuxChangedEventArgs ev) { }
    public virtual void OnScp079LeveledUp(Scp079LeveledUpEventArgs ev) { }
    public virtual void OnScp079MapToggled(Scp079MapToggledEventArgs ev) { }
    public virtual void OnScp096ChangedState(Scp096ChangedStateEventArgs ev) { }
    public virtual void OnScp106ChangedVigor(Scp106ChangedVigorEventArgs ev) { }
    public virtual void OnScp106ChangedSubmersionStatus(Scp106ChangedSubmersionStatusEventArgs ev) { }
    public virtual void OnScp914ProcessedPickup(Scp914ProcessedPickupEventArgs ev) { }
    public virtual void OnScp914ProcessedInventoryItem(Scp914ProcessedInventoryItemEventArgs ev) { }
    public virtual void OnServerMapGenerated(MapGeneratedEventArgs ev) { }
    public virtual void OnServerPickupCreated(PickupCreatedEventArgs ev) { }
    public virtual void OnServerPickupDestroyed(PickupDestroyedEventArgs ev) { }
    public virtual void OnServerDoorLockChanged(DoorLockChangedEventArgs ev) { }
    public virtual void OnServerElevatorSequenceChanged(ElevatorSequenceChangedEventArgs ev) { }
    public virtual void OnServerModifiedFactionInfluence(ModifiedFactionInfluenceEventArgs ev) { }
    public virtual void OnServerCommandExecuting(CommandExecutingEventArgs ev) { }
    public virtual void OnServerCommandExecuted(CommandExecutedEventArgs ev) { }
    public virtual void OnServerSendingAdminChat(SendingAdminChatEventArgs ev) { }
    public virtual void OnServerSentAdminChat(SentAdminChatEventArgs ev) { }
    public virtual void OnServerBanIssuing(BanIssuingEventArgs ev) { }
    public virtual void OnServerBanIssued(BanIssuedEventArgs ev) { }
    public virtual void OnServerBanUpdating(BanUpdatingEventArgs ev) { }
    public virtual void OnServerBanUpdated(BanUpdatedEventArgs ev) { }
    public virtual void OnServerBanRevoking(BanRevokingEventArgs ev) { }
    public virtual void OnServerBanRevoked(BanRevokedEventArgs ev) { }
    public virtual void OnServerModifyingFactionInfluence(ModifyingFactionInfluenceEventArgs ev) { }
    public virtual void OnServerAchievingMilestone(AchievingMilestoneEventArgs ev) { }
    public virtual void OnServerAchievedMilestone(AchievedMilestoneEventArgs ev) { }
    public virtual void OnPlayerSendingVoiceMessage(PlayerSendingVoiceMessageEventArgs ev) { }
    public virtual void OnObjectiveCompleting(ObjectiveCompletingBaseEventArgs ev) { }
    public virtual void OnObjectiveCompleted(ObjectiveCompletedBaseEventArgs ev) { }
    public virtual void OnObjectiveKillingEnemyCompleting(EnemyKillingObjectiveEventArgs ev) { }
    public virtual void OnObjectiveKilledEnemyCompleted(EnemyKilledObjectiveEventArgs ev) { }
    public virtual void OnObjectiveEscapingCompleting(EscapingObjectiveEventArgs ev) { }
    public virtual void OnObjectiveEscapedCompleted(EscapedObjectiveEventArgs ev) { }
    public virtual void OnObjectiveActivatingGeneratorCompleting(GeneratorActivatingObjectiveEventArgs ev) { }
    public virtual void OnObjectiveActivatedGeneratorCompleted(GeneratorActivatedObjectiveEventArgs ev) { }
    public virtual void OnObjectiveDamagingScpCompleting(ScpDamagingObjectiveEventArgs ev) { }
    public virtual void OnObjectiveDamagedScpCompleted(ScpDamagedObjectiveEventArgs ev) { }
    public virtual void OnObjectivePickingScpItemCompleting(ScpItemPickingObjectiveEventArgs ev) { }
    public virtual void OnObjectivePickedScpItemCompleted(ScpItemPickedObjectiveEventArgs ev) { }
    public virtual void OnServerWaveTeamSelected(WaveTeamSelectedEventArgs ev) { }
    public virtual void OnServerCassieQueuedAnnouncement(CassieQueuedAnnouncementEventArgs ev) { }
}

public static class CustomHandlersManager
{
    public static void RegisterEventsHandler<T>(T handler) where T : CustomEventsHandler
    {
        Dictionary<string, FieldInfo> events = AllEvents.Groups
            .SelectMany(group => group.GetFields(BindingFlags.Public | BindingFlags.Static))
            .ToDictionary(field => $"On{field.DeclaringType!.Name[..^"Events".Length]}{field.Name}");
        foreach (MethodInfo method in handler.GetType().GetMethods(BindingFlags.Public | BindingFlags.Instance))
        {
            Type? origin = method.GetBaseDefinition().DeclaringType;
            if (origin == typeof(CustomEventsHandler) && method.DeclaringType != origin)
            {
                FieldInfo field = events[method.Name];
                Type type = field.FieldType.IsGenericType
                    ? typeof(LabEventHandler<>).MakeGenericType(field.FieldType.GetGenericArguments())
                    : typeof(LabEventHandler);
                (IHandlers Event, Delegate Handler) entry = ((IHandlers)field.GetValue(null)!, method.CreateDelegate(type, handler));
                entry.Event.Add(entry.Handler);
                handler.Registered.Add(entry);
            }
            // It overrides a method that LabAPI has and the bridge lacks: the runtime takes it for a new one.
            else if (origin != typeof(CustomEventsHandler) && method is { IsVirtual: true, IsFinal: false } && IsHandler(method))
                Logger.Write("LabAPI", "WARN", $"{handler.GetType().Assembly.GetName().Name} waits for an event the bridge does not have yet: {method.Name}");
        }
    }

    private static bool IsHandler(MethodInfo method)
    {
        if (!Groups.Any(group => method.Name.StartsWith(group, StringComparison.Ordinal)))
            return false;
        try
        {
            ParameterInfo[] parameters = method.GetParameters();
            return method.ReturnType == typeof(void) && parameters.Length < 2 && parameters.All(parameter =>
                parameter.ParameterType.Namespace?.StartsWith("LabApi.Events.Arguments", StringComparison.Ordinal) == true);
        }
        // The bridge lacks the class of its argument as well.
        catch (Exception e) when (e is TypeLoadException or FileNotFoundException)
        {
            return true;
        }
    }

    private static readonly string[] Groups = ["OnPlayer", "OnServer", "OnWarhead", "OnScp", "OnObjective"];

    public static void UnregisterEventsHandler<T>(T handler) where T : CustomEventsHandler
    {
        foreach ((IHandlers labEvent, Delegate method) in handler.Registered)
            labEvent.Remove(method);
        handler.Registered.Clear();
    }
}
