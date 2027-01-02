using System.Reflection;
using LabApi.Events.Arguments.Interfaces;
using LabApi.Features.Console;
using LabApi.Loader.Features.Plugins.Enums;

namespace LabApi.Events
{
    public delegate void LabEventHandler();

    public delegate void LabEventHandler<in TEventArgs>(TEventArgs ev) where TEventArgs : EventArgs;

    /// <summary>Handlers by priority, then in the order they were added. One that throws does not stop the others.</summary>
    internal sealed class HandlerList<T> where T : Delegate
    {
        private readonly List<(LoadPriority Priority, T Handler, string Method)> _handlers = [];

        /// <param name="otherwise">For a handler that does not name one itself.</param>
        public void Add(T handler, LoadPriority otherwise = LoadPriority.Medium)
        {
            LoadPriority priority = handler.Method.GetCustomAttribute<Attributes.EventPriorityAttribute>()?.Priority ?? otherwise;
            int at = _handlers.FindIndex(known => known.Priority > priority);
            _handlers.Insert(at < 0 ? _handlers.Count : at, (priority, handler, UnityEngine.PluginMeter.Describe(handler.Method)));
        }

        public void Remove(T handler)
        {
            int at = _handlers.FindIndex(known => known.Handler == handler);
            if (at >= 0)
                _handlers.RemoveAt(at);
        }

        public bool IsEmpty => _handlers.Count == 0;
        public T[] All => [.. _handlers.Select(known => known.Handler)];
        public void Clear() => _handlers.Clear();

        public void Invoke(Action<T> call)
        {
            foreach ((_, T handler, string method) in _handlers.ToArray())
            {
                string plugin = handler.Method.DeclaringType?.Assembly.GetName().Name ?? "LabAPI";
                string? outer = Logger.Running;
                Logger.Running = plugin;
                try
                {
                    using (UnityEngine.PluginMeter.Measure(plugin, method))
                        call(handler);
                }
                catch (Exception e) { Logger.Write(plugin, "ERROR", $"Event handler {handler.Method.Name} failed: {e}"); }
                finally { Logger.Running = outer; }
            }
        }
    }

    internal interface IHandlers
    {
        void Clear();
        void Add(Delegate handler);
        void Remove(Delegate handler);
        bool IsUsed { get; }
    }

    public class LabEvent : IHandlers
    {
        private readonly HandlerList<LabEventHandler> _handlers = new();

        public static LabEvent operator +(LabEvent labEvent, LabEventHandler handler)
        {
            labEvent._handlers.Add(handler);
            return labEvent;
        }

        public static LabEvent operator -(LabEvent labEvent, LabEventHandler handler)
        {
            labEvent._handlers.Remove(handler);
            return labEvent;
        }

        internal bool IsUsed => !_handlers.IsEmpty;
        bool IHandlers.IsUsed => IsUsed;
        void IHandlers.Clear() => _handlers.Clear();
        void IHandlers.Add(Delegate handler) => _handlers.Add((LabEventHandler)handler);
        void IHandlers.Remove(Delegate handler) => _handlers.Remove((LabEventHandler)handler);
        internal void Invoke() => _handlers.Invoke(handler => handler());
    }

    public class LabEvent<TEventArgs> : IHandlers where TEventArgs : EventArgs
    {
        private readonly HandlerList<LabEventHandler<TEventArgs>> _handlers = new();

        public static LabEvent<TEventArgs> operator +(LabEvent<TEventArgs> labEvent, LabEventHandler<TEventArgs> handler)
        {
            labEvent._handlers.Add(handler);
            return labEvent;
        }

        public static LabEvent<TEventArgs> operator -(LabEvent<TEventArgs> labEvent, LabEventHandler<TEventArgs> handler)
        {
            labEvent._handlers.Remove(handler);
            return labEvent;
        }

        internal bool IsUsed => !_handlers.IsEmpty;
        bool IHandlers.IsUsed => IsUsed;
        void IHandlers.Clear() => _handlers.Clear();
        void IHandlers.Add(Delegate handler) => _handlers.Add((LabEventHandler<TEventArgs>)handler);
        void IHandlers.Remove(Delegate handler) => _handlers.Remove((LabEventHandler<TEventArgs>)handler);
        internal void Invoke(TEventArgs args) => _handlers.Invoke(handler => handler(args));
    }
}

namespace LabApi.Events.Attributes
{
    [AttributeUsage(AttributeTargets.Method)]
    public class EventPriorityAttribute(LoadPriority priority) : Attribute
    {
        public LoadPriority Priority { get; } = priority;
    }
}

namespace LabApi.Events.Handlers
{
    using Arguments.ObjectiveEvents;
    using Arguments.PlayerEvents;
    using Arguments.Scp0492Events;
    using Arguments.ScpEvents;
    using Arguments.Scp049Events;
    using Arguments.Scp096Events;
    using Arguments.Scp079Events;
    using Arguments.Scp106Events;
    using Arguments.Scp173Events;
    using Arguments.Scp939Events;
    using Arguments.Scp3114Events;
    using Arguments.Scp914Events;
    using Arguments.ServerEvents;
    using Arguments.WarheadEvents;

    // Only events the server raises are here, so that a plugin that needs another one says so when it loads.
    public static class PlayerEvents
    {
        public static LabEvent<PlayerJoinedEventArgs> Joined = new();
        public static LabEvent<PlayerLeftEventArgs> Left = new();
        public static LabEvent<PlayerPreAuthenticatedEventArgs> PreAuthenticated = new();
        public static LabAsyncEvent<PlayerAuthenticatingEventArgs> Authenticating = new();
        public static LabEvent<PlayerValidatedVisibilityEventArgs> ValidatedVisibility = new();
        public static LabEvent<PlayerReceivingVoiceMessageEventArgs> ReceivingVoiceMessage = new();
        public static LabEvent<PlayerSendingVoiceMessageEventArgs> SendingVoiceMessage = new();
        public static LabEvent<PlayerChangedRoleEventArgs> ChangedRole = new();
        public static LabEvent<PlayerSpawnedEventArgs> Spawned = new();
        public static LabEvent<PlayerInteractingDoorEventArgs> InteractingDoor = new();
        public static LabEvent<PlayerInteractingLockerEventArgs> InteractingLocker = new();
        public static LabEvent<PlayerUnlockingGeneratorEventArgs> UnlockingGenerator = new();
        public static LabEvent<PlayerUnlockingWarheadButtonEventArgs> UnlockingWarheadButton = new();
        public static LabEvent<PlayerEscapingEventArgs> Escaping = new();
        public static LabEvent<PlayerEscapedEventArgs> Escaped = new();
        public static LabEvent<PlayerHurtingEventArgs> Hurting = new();
        public static LabEvent<PlayerHurtEventArgs> Hurt = new();
        public static LabEvent<PlayerEffectUpdatingEventArgs> UpdatingEffect = new();
        public static LabEvent<PlayerFlippingCoinEventArgs> FlippingCoin = new();
        public static LabEvent<PlayerPickingUpItemEventArgs> PickingUpItem = new();
        public static LabEvent<PlayerChangingItemEventArgs> ChangingItem = new();
        public static LabEvent<PlayerChangedItemEventArgs> ChangedItem = new();
        public static LabEvent<PlayerUsingItemEventArgs> UsingItem = new();
        public static LabEvent<PlayerUsedItemEventArgs> UsedItem = new();
        public static LabEvent<PlayerDyingEventArgs> Dying = new();
        public static LabEvent<PlayerDeathEventArgs> Death = new();
        public static LabEvent<PlayerChangingRoleEventArgs> ChangingRole = new();
        public static LabEvent<PlayerEffectUpdatedEventArgs> UpdatedEffect = new();
        public static LabEvent<PlayerCuffingEventArgs> Cuffing = new();
        public static LabEvent<PlayerCuffedEventArgs> Cuffed = new();
        public static LabEvent<PlayerUncuffingEventArgs> Uncuffing = new();
        public static LabEvent<PlayerUncuffedEventArgs> Uncuffed = new();
        public static LabEvent<PlayerDroppingItemEventArgs> DroppingItem = new();
        public static LabEvent<PlayerDroppedItemEventArgs> DroppedItem = new();
        public static LabEvent<PlayerPickedUpItemEventArgs> PickedUpItem = new();
        public static LabEvent<PlayerThrowingProjectileEventArgs> ThrowingProjectile = new();
        public static LabEvent<PlayerThrewProjectileEventArgs> ThrewProjectile = new();
        public static LabEvent<PlayerShootingWeaponEventArgs> ShootingWeapon = new();
        public static LabEvent<PlayerShotWeaponEventArgs> ShotWeapon = new();
        public static LabEvent<PlayerDryFiredWeaponEventArgs> DryFiredWeapon = new();
        public static LabEvent<PlayerReloadingWeaponEventArgs> ReloadingWeapon = new();
        public static LabEvent<PlayerReloadedWeaponEventArgs> ReloadedWeapon = new();
        public static LabEvent<PlayerUnloadingWeaponEventArgs> UnloadingWeapon = new();
        public static LabEvent<PlayerUnloadedWeaponEventArgs> UnloadedWeapon = new();
        public static LabEvent<PlayerCancelledUsingItemEventArgs> CancelledUsingItem = new();
        public static LabEvent<PlayerToggledRadioEventArgs> ToggledRadio = new();
        public static LabEvent<PlayerEnteringPocketDimensionEventArgs> EnteringPocketDimension = new();
        public static LabEvent<PlayerEnteredPocketDimensionEventArgs> EnteredPocketDimension = new();
        public static LabEvent<PlayerLeftPocketDimensionEventArgs> LeftPocketDimension = new();
        public static LabEvent<PlayerTriggeringTeslaEventArgs> TriggeringTesla = new();
        public static LabEvent<PlayerTriggeredTeslaEventArgs> TriggeredTesla = new();
        public static LabEvent<PlayerInteractingScp330EventArgs> InteractingScp330 = new();
        public static LabEvent<PlayerInteractedDoorEventArgs> InteractedDoor = new();
        public static LabEvent<PlayerInteractedElevatorEventArgs> InteractedElevator = new();
        public static LabEvent<PlayerInteractedLockerEventArgs> InteractedLocker = new();
        public static LabEvent<PlayerOpenedGeneratorEventArgs> OpenedGenerator = new();
        public static LabEvent<PlayerClosedGeneratorEventArgs> ClosedGenerator = new();
        public static LabEvent<PlayerActivatedGeneratorEventArgs> ActivatedGenerator = new();
        public static LabEvent<PlayerDeactivatedGeneratorEventArgs> DeactivatedGenerator = new();
        public static LabEvent<PlayerUnlockedGeneratorEventArgs> UnlockedGenerator = new();
        public static LabEvent<PlayerUnlockedWarheadButtonEventArgs> UnlockedWarheadButton = new();
        public static LabEvent<PlayerInteractedWarheadLeverEventArgs> InteractedWarheadLever = new();
        public static LabEvent<PlayerChangedSpectatorEventArgs> ChangedSpectator = new();
        public static LabEvent<PlayerSpawnedRagdollEventArgs> SpawnedRagdoll = new();
        public static LabEvent<PlayerRoomChangedEventArgs> RoomChanged = new();
        public static LabEvent<PlayerZoneChangedEventArgs> ZoneChanged = new();
        public static LabEvent<PlayerDroppingAmmoEventArgs> DroppingAmmo = new();
        public static LabEvent<PlayerDroppedAmmoEventArgs> DroppedAmmo = new();
        public static LabEvent<PlayerSearchingPickupEventArgs> SearchingPickup = new();
        public static LabEvent<PlayerSearchedPickupEventArgs> SearchedPickup = new();
        public static LabEvent<PlayerSearchingAmmoEventArgs> SearchingAmmo = new();
        public static LabEvent<PlayerSearchedAmmoEventArgs> SearchedAmmo = new();
        public static LabEvent<PlayerSearchingArmorEventArgs> SearchingArmor = new();
        public static LabEvent<PlayerSearchedArmorEventArgs> SearchedArmor = new();
        public static LabEvent<PlayerPickingUpAmmoEventArgs> PickingUpAmmo = new();
        public static LabEvent<PlayerPickedUpAmmoEventArgs> PickedUpAmmo = new();
        public static LabEvent<PlayerPickingUpArmorEventArgs> PickingUpArmor = new();
        public static LabEvent<PlayerPickedUpArmorEventArgs> PickedUpArmor = new();
        public static LabEvent<PlayerPickingUpScp330EventArgs> PickingUpScp330 = new();
        public static LabEvent<PlayerPickedUpScp330EventArgs> PickedUpScp330 = new();
        public static LabEvent<PlayerTogglingRadioEventArgs> TogglingRadio = new();
        public static LabEvent<PlayerChangingRadioRangeEventArgs> ChangingRadioRange = new();
        public static LabEvent<PlayerChangedRadioRangeEventArgs> ChangedRadioRange = new();
        public static LabEvent<PlayerTogglingFlashlightEventArgs> TogglingFlashlight = new();
        public static LabEvent<PlayerToggledFlashlightEventArgs> ToggledFlashlight = new();
        public static LabEvent<PlayerTogglingWeaponFlashlightEventArgs> TogglingWeaponFlashlight = new();
        public static LabEvent<PlayerToggledWeaponFlashlightEventArgs> ToggledWeaponFlashlight = new();
        public static LabEvent<PlayerChangingAttachmentsEventArgs> ChangingAttachments = new();
        public static LabEvent<PlayerChangedAttachmentsEventArgs> ChangedAttachments = new();
        public static LabEvent<PlayerDryFiringWeaponEventArgs> DryFiringWeapon = new();
        public static LabEvent<PlayerInteractingElevatorEventArgs> InteractingElevator = new();
        public static LabEvent<PlayerInteractingGeneratorEventArgs> InteractingGenerator = new();
        public static LabEvent<PlayerInteractedGeneratorEventArgs> InteractedGenerator = new();
        public static LabEvent<PlayerOpeningGeneratorEventArgs> OpeningGenerator = new();
        public static LabEvent<PlayerClosingGeneratorEventArgs> ClosingGenerator = new();
        public static LabEvent<PlayerActivatingGeneratorEventArgs> ActivatingGenerator = new();
        public static LabEvent<PlayerDeactivatingGeneratorEventArgs> DeactivatingGenerator = new();
        public static LabEvent<PlayerInteractingWarheadLeverEventArgs> InteractingWarheadLever = new();
        public static LabEvent<PlayerTogglingNoclipEventArgs> TogglingNoclip = new();
        public static LabEvent<PlayerToggledNoclipEventArgs> ToggledNoclip = new();
        public static LabEvent<PlayerSpawningEventArgs> Spawning = new();
        public static LabEvent<PlayerReceivingLoadoutEventArgs> ReceivingLoadout = new();
        public static LabEvent<PlayerReceivedLoadoutEventArgs> ReceivedLoadout = new();
        public static LabEvent<PlayerReportingPlayerEventArgs> ReportingPlayer = new();
        public static LabEvent<PlayerReportedPlayerEventArgs> ReportedPlayer = new();
        public static LabEvent<PlayerReportingCheaterEventArgs> ReportingCheater = new();
        public static LabEvent<PlayerReportedCheaterEventArgs> ReportedCheater = new();
        public static LabEvent<PlayerKickingEventArgs> Kicking = new();
        public static LabEvent<PlayerKickedEventArgs> Kicked = new();
        public static LabEvent<PlayerBanningEventArgs> Banning = new();
        public static LabEvent<PlayerBannedEventArgs> Banned = new();
        public static LabEvent<PlayerMutingEventArgs> Muting = new();
        public static LabEvent<PlayerMutedEventArgs> Muted = new();
        public static LabEvent<PlayerUnmutingEventArgs> Unmuting = new();
        public static LabEvent<PlayerUnmutedEventArgs> Unmuted = new();
        public static LabEvent<PlayerAimedWeaponEventArgs> AimedWeapon = new();
        public static LabEvent<PlayerInteractedToyEventArgs> InteractedToy = new();
        public static LabEvent<PlayerSearchedToyEventArgs> SearchedToy = new();
        public static LabEvent<PlayerChangedNicknameEventArgs> ChangedNickname = new();
        public static LabEvent<PlayerFlippedCoinEventArgs> FlippedCoin = new();
        public static LabEvent<PlayerEnteredHazardEventArgs> EnteredHazard = new();
        public static LabEvent<PlayerLeftHazardEventArgs> LeftHazard = new();
    }

    public static class ServerEvents
    {
        public static LabEvent WaitingForPlayers = new();
        public static LabEvent RoundStarted = new();
        public static LabEvent RoundRestarted = new();
        public static LabEvent<RoundEndedEventArgs> RoundEnded = new();
        public static LabEvent<WaveRespawnedEventArgs> WaveRespawned = new();
        public static LabEvent<ProjectileExplodingEventArgs> ProjectileExploding = new();
        public static LabEvent<RoundEndingEventArgs> RoundEnding = new();
        public static LabEvent<WaveRespawningEventArgs> WaveRespawning = new();
        public static LabEvent<ProjectileExplodedEventArgs> ProjectileExploded = new();
        public static LabEvent<LczDecontaminationAnnouncedEventArgs> LczDecontaminationAnnounced = new();
        public static LabEvent<GeneratorActivatedEventArgs> GeneratorActivated = new();
        public static LabEvent<CassiePlayingAnnouncementEventArgs> CassiePlayingAnnouncement = new();
        public static LabEvent<CassiePlayedAnnouncementEventArgs> CassiePlayedAnnouncement = new();
        public static LabEvent LczDecontaminationStarted = new();
        public static LabEvent<MapGeneratedEventArgs> MapGenerated = new();
        public static LabEvent<PickupCreatedEventArgs> PickupCreated = new();
        public static LabEvent<PickupDestroyedEventArgs> PickupDestroyed = new();
        public static LabEvent<DoorLockChangedEventArgs> DoorLockChanged = new();
        public static LabEvent<ElevatorSequenceChangedEventArgs> ElevatorSequenceChanged = new();
        public static LabEvent<ModifiedFactionInfluenceEventArgs> ModifiedFactionInfluence = new();
        public static LabEvent<WaveTeamSelectedEventArgs> WaveTeamSelected = new();
        public static LabEvent<CassieQueuedAnnouncementEventArgs> CassieQueuedAnnouncement = new();
        public static LabEvent<CommandExecutingEventArgs> CommandExecuting = new();
        public static LabEvent<CommandExecutedEventArgs> CommandExecuted = new();
        public static LabEvent<SendingAdminChatEventArgs> SendingAdminChat = new();
        public static LabEvent<SentAdminChatEventArgs> SentAdminChat = new();
        public static LabEvent<BanIssuingEventArgs> BanIssuing = new();
        public static LabEvent<BanIssuedEventArgs> BanIssued = new();
        public static LabEvent<BanUpdatingEventArgs> BanUpdating = new();
        public static LabEvent<BanUpdatedEventArgs> BanUpdated = new();
        public static LabEvent<BanRevokingEventArgs> BanRevoking = new();
        public static LabEvent<BanRevokedEventArgs> BanRevoked = new();
        public static LabEvent<ModifyingFactionInfluenceEventArgs> ModifyingFactionInfluence = new();
        public static LabEvent<AchievingMilestoneEventArgs> AchievingMilestone = new();
        public static LabEvent<AchievedMilestoneEventArgs> AchievedMilestone = new();
    }

    public static class Scp096Events
    {
        public static LabEvent<Scp096AddingTargetEventArgs> AddingTarget = new();
        public static LabEvent<Scp096AddedTargetEventArgs> AddedTarget = new();
        public static LabEvent<Scp096ChargingEventArgs> Charging = new();
        public static LabEvent<Scp096ChargedEventArgs> Charged = new();
        public static LabEvent<Scp096PryingGateEventArgs> PryingGate = new();
        public static LabEvent<Scp096PriedGateEventArgs> PriedGate = new();
        public static LabEvent<Scp096TryingNotToCryEventArgs> TryingNotToCry = new();
        public static LabEvent<Scp096TriedNotToCryEventArgs> TriedNotToCry = new();
        public static LabEvent<Scp096ChangedStateEventArgs> ChangedState = new();
    }

    public static class Scp914Events
    {
        public static LabEvent<Scp914ActivatedEventArgs> Activated = new();
        public static LabEvent<Scp914KnobChangedEventArgs> KnobChanged = new();
        public static LabEvent<Scp914ActivatingEventArgs> Activating = new();
        public static LabEvent<Scp914KnobChangingEventArgs> KnobChanging = new();
        public static LabEvent<Scp914ProcessedPickupEventArgs> ProcessedPickup = new();
        public static LabEvent<Scp914ProcessedInventoryItemEventArgs> ProcessedInventoryItem = new();
    }

    public static class Scp049Events
    {
        public static LabEvent<Scp049ResurrectedBodyEventArgs> ResurrectedBody = new();
        public static LabEvent<Scp049AttackingEventArgs> Attacking = new();
        public static LabEvent<Scp049AttackedEventArgs> Attacked = new();
        public static LabEvent<Scp049UsingSenseEventArgs> UsingSense = new();
        public static LabEvent<Scp049UsedSenseEventArgs> UsedSense = new();
        public static LabEvent<Scp049UsingDoctorsCallEventArgs> UsingDoctorsCall = new();
        public static LabEvent<Scp049UsedDoctorsCallEventArgs> UsedDoctorsCall = new();
        public static LabEvent<Scp049SenseLostTargetEventArgs> SenseLostTarget = new();
        public static LabEvent<Scp049SenseKilledTargetEventArgs> SenseKilledTarget = new();
    }

    public static class WarheadEvents
    {
        public static LabEvent<WarheadDetonatedEventArgs> Detonated = new();
        public static LabEvent<WarheadStartingEventArgs> Starting = new();
        public static LabEvent<WarheadStartedEventArgs> Started = new();
        public static LabEvent<WarheadStoppingEventArgs> Stopping = new();
        public static LabEvent<WarheadStoppedEventArgs> Stopped = new();
    }

    public static class Scp079Events
    {
        public static LabEvent<Scp079ChangingCameraEventArgs> ChangingCamera = new();
        public static LabEvent<Scp079ChangedCameraEventArgs> ChangedCamera = new();
        public static LabEvent<Scp079BlackingOutRoomEventArgs> BlackingOutRoom = new();
        public static LabEvent<Scp079BlackedOutRoomEventArgs> BlackedOutRoom = new();
        public static LabEvent<Scp079BlackingOutZoneEventArgs> BlackingOutZone = new();
        public static LabEvent<Scp079BlackedOutZoneEventArgs> BlackedOutZone = new();
        public static LabEvent<Scp079LockingDownRoomEventArgs> LockingDownRoom = new();
        public static LabEvent<Scp079LockedDownRoomEventArgs> LockedDownRoom = new();
        public static LabEvent<Scp079LockingDoorEventArgs> LockingDoor = new();
        public static LabEvent<Scp079LockedDoorEventArgs> LockedDoor = new();
        public static LabEvent<Scp079UnlockingDoorEventArgs> UnlockingDoor = new();
        public static LabEvent<Scp079UnlockedDoorEventArgs> UnlockedDoor = new();
        public static LabEvent<Scp079UsingTeslaEventArgs> UsingTesla = new();
        public static LabEvent<Scp079UsedTeslaEventArgs> UsedTesla = new();
        public static LabEvent<Scp079AuxChangedEventArgs> AuxChanged = new();
        public static LabEvent<Scp079LeveledUpEventArgs> LeveledUp = new();
        public static LabEvent<Scp079MapToggledEventArgs> MapToggled = new();
    }

    public static class Scp106Events
    {
        public static LabEvent<Scp106AttackingEventArgs> Attacking = new();
        public static LabEvent<Scp106AttackedEventArgs> Attacked = new();
        public static LabEvent<Scp106ChangingStalkModeEventArgs> ChangingStalkMode = new();
        public static LabEvent<Scp106ChangedStalkModeEventArgs> ChangedStalkMode = new();
        public static LabEvent<Scp106UsingHunterAtlasEventArgs> UsingHunterAtlas = new();
        public static LabEvent<Scp106UsedHunterAtlasEventArgs> UsedHunterAtlas = new();
        public static LabEvent<Scp106ChangedVigorEventArgs> ChangedVigor = new();
        public static LabEvent<Scp106ChangedSubmersionStatusEventArgs> ChangedSubmersionStatus = new();
    }

    public static class Scp173Events
    {
        public static LabEvent<Scp173BreakneckSpeedChangingEventArgs> BreakneckSpeedChanging = new();
        public static LabEvent<Scp173BreakneckSpeedChangedEventArgs> BreakneckSpeedChanged = new();
        public static LabEvent<Scp173CreatingTantrumEventArgs> CreatingTantrum = new();
        public static LabEvent<Scp173CreatedTantrumEventArgs> CreatedTantrum = new();
        public static LabEvent<Scp173SnappingEventArgs> Snapping = new();
        public static LabEvent<Scp173SnappedEventArgs> Snapped = new();
        public static LabEvent<Scp173TeleportingEventArgs> Teleporting = new();
        public static LabEvent<Scp173TeleportedEventArgs> Teleported = new();
    }

    public static class Scp939Events
    {
        public static LabEvent<Scp939AttackingEventArgs> Attacking = new();
        public static LabEvent<Scp939AttackedEventArgs> Attacked = new();
        public static LabEvent<Scp939CreatingAmnesticCloudEventArgs> CreatingAmnesticCloud = new();
        public static LabEvent<Scp939CreatedAmnesticCloudEventArgs> CreatedAmnesticCloud = new();
        public static LabEvent<Scp939LungingEventArgs> Lunging = new();
        public static LabEvent<Scp939LungedEventArgs> Lunged = new();
    }

    public static class Scp3114Events
    {
        public static LabEvent<Scp3114DisguisingEventArgs> Disguising = new();
        public static LabEvent<Scp3114DisguisedEventArgs> Disguised = new();
        public static LabEvent<Scp3114RevealingEventArgs> Revealing = new();
        public static LabEvent<Scp3114RevealedEventArgs> Revealed = new();
        public static LabEvent<Scp3114StrangleStartingEventArgs> StrangleStarting = new();
        public static LabEvent<Scp3114StrangleStartedEventArgs> StrangleStarted = new();
        public static LabEvent<Scp3114StartingDanceEventArgs> StartDancing = new();
        public static LabEvent<Scp3114StartedDanceEventArgs> Dance = new();
    }

    public static class ScpEvents
    {
        public static LabEvent<ScpHumeShieldBrokenEventArgs> HumeShieldBroken = new();
    }

    public static class Scp0492Events
    {
        public static LabEvent<Scp0492StartedConsumingCorpseEventArgs> StartedConsumingCorpse = new();
        public static LabEvent<Scp0492ConsumedCorpseEventArgs> ConsumedCorpse = new();
    }

    /// <summary>What brings a faction's next wave closer. The general events come after the one that says what it was.</summary>
    public static class ObjectiveEvents
    {
        public static LabEvent<ObjectiveCompletingBaseEventArgs> Completing = new();
        public static LabEvent<ObjectiveCompletedBaseEventArgs> Completed = new();
        public static LabEvent<EnemyKillingObjectiveEventArgs> KillingEnemyCompleting = new();
        public static LabEvent<EnemyKilledObjectiveEventArgs> KilledEnemyCompleted = new();
        public static LabEvent<EscapingObjectiveEventArgs> EscapingCompleting = new();
        public static LabEvent<EscapedObjectiveEventArgs> EscapedCompleted = new();
        public static LabEvent<GeneratorActivatingObjectiveEventArgs> ActivatingGeneratorCompleting = new();
        public static LabEvent<GeneratorActivatedObjectiveEventArgs> ActivatedGeneratorCompleted = new();
        public static LabEvent<ScpDamagingObjectiveEventArgs> DamagingScpCompleting = new();
        public static LabEvent<ScpDamagedObjectiveEventArgs> DamagedScpCompleted = new();
        public static LabEvent<ScpItemPickingObjectiveEventArgs> PickingScpItemCompleting = new();
        public static LabEvent<ScpItemPickedObjectiveEventArgs> PickedScpItemCompleted = new();
    }

    internal static class AllEvents
    {
        public static readonly Type[] Groups =
        [
            typeof(PlayerEvents), typeof(ServerEvents), typeof(WarheadEvents), typeof(Scp049Events), typeof(Scp096Events), typeof(Scp914Events),
            typeof(Scp079Events), typeof(Scp106Events), typeof(Scp173Events), typeof(Scp939Events), typeof(Scp3114Events),
            typeof(Scp0492Events),
            typeof(ScpEvents), typeof(ObjectiveEvents),
        ];

        /// <summary>Forgets every handler.</summary>
        public static void Clear()
        {
            foreach (FieldInfo field in Groups.SelectMany(group => group.GetFields(BindingFlags.Public | BindingFlags.Static)))
                ((IHandlers)field.GetValue(null)!).Clear();
        }
    }
}
