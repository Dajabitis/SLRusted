using CustomPlayerEffects;
using InventorySystem.Items.Usables.Scp330;
using LabApi.Features.Wrappers;
using MapGeneration;
using PlayerRoles;
using Scp914;
using UnityEngine;

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    /// <summary>After a death the server only tells about the new role: nothing here changes it.</summary>
    public class PlayerChangingRoleEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerChangingRoleEventArgs(Player player, PlayerRoleBase oldRole, RoleTypeId newRole, RoleChangeReason changeReason, RoleSpawnFlags spawnFlags) =>
            (Player, OldRole, NewRole, ChangeReason, SpawnFlags) = (player, oldRole, newRole, changeReason, spawnFlags);
        public Player Player { get; }
        public PlayerRoleBase OldRole { get; }
        public RoleTypeId NewRole { get; set; }
        public RoleChangeReason ChangeReason { get; }
        public RoleSpawnFlags SpawnFlags { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Comes a frame after the change.</summary>
    public class PlayerEffectUpdatedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerEffectUpdatedEventArgs(Player player, StatusEffectBase effect, byte intensity, float duration) =>
            (Player, Effect, Intensity, Duration) = (player, effect, intensity, duration);
        public Player Player { get; }
        public StatusEffectBase Effect { get; }
        public byte Intensity { get; }
        public float Duration { get; }
    }

    public class PlayerCuffingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerCuffingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerCuffedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerCuffedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class PlayerUncuffingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerUncuffingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUncuffedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUncuffedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class PlayerDroppingItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDroppingItemEventArgs(Player player, Item item, bool isThrown) =>
            (Player, Item, Throw) = (player, item, isThrown);
        public Player Player { get; }
        public Item Item { get; }
        public bool Throw { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerDroppedItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDroppedItemEventArgs(Player player, Pickup pickup, bool isThrown) =>
            (Player, Pickup, Throw) = (player, pickup, isThrown);
        public Player Player { get; }
        public Pickup Pickup { get; }
        public bool Throw { get; }
    }

    public class PlayerPickedUpItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpItemEventArgs(Player player, Item item) =>
            (Player, Item) = (player, item);
        public Player Player { get; }
        public Item Item { get; }
    }

    public class PlayerThrowingProjectileEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerThrowingProjectileEventArgs(Player player, ThrowableItem throwableItem, bool fullForce) =>
            (Player, ThrowableItem, FullForce) = (player, throwableItem, fullForce);
        public Player Player { get; }
        public ThrowableItem ThrowableItem { get; }
        public bool FullForce { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerThrewProjectileEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerThrewProjectileEventArgs(Player player, ThrowableItem throwableItem, Projectile projectile, bool fullForce) =>
            (Player, ThrowableItem, Projectile, FullForce) = (player, throwableItem, projectile, fullForce);
        public Player Player { get; }
        public ThrowableItem ThrowableItem { get; }
        public Projectile Projectile { get; }
        public bool FullForce { get; }
    }

    public class PlayerShootingWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerShootingWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerShotWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerShotWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    public class PlayerDryFiredWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDryFiredWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    /// <summary>Only for a reload that the game allows.</summary>
    public class PlayerReloadingWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerReloadingWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerReloadedWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerReloadedWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    /// <summary>Only for what the game allows.</summary>
    public class PlayerUnloadingWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerUnloadingWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnloadedWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnloadedWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    public class PlayerCancelledUsingItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerCancelledUsingItemEventArgs(Player player, UsableItem usableItem) =>
            (Player, UsableItem) = (player, usableItem);
        public Player Player { get; }
        public UsableItem UsableItem { get; }
    }

    /// <summary>Also when only the range changes.</summary>
    public class PlayerToggledRadioEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledRadioEventArgs(Player player, RadioItem radioItem, bool newState) =>
            (Player, RadioItem, NewState) = (player, radioItem, newState);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public bool NewState { get; }
    }

    /// <summary>Refused, the hit of SCP-106 still hurts.</summary>
    public class PlayerEnteringPocketDimensionEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerEnteringPocketDimensionEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerEnteredPocketDimensionEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerEnteredPocketDimensionEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerLeftPocketDimensionEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerLeftPocketDimensionEventArgs(Player player, bool isSuccessful) =>
            (Player, IsSuccessful) = (player, isSuccessful);
        public Player Player { get; }
        public bool IsSuccessful { get; }
    }

    /// <summary>Asked again on every tick that a refused player stays in range.</summary>
    public class PlayerTriggeringTeslaEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTriggeringTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerTriggeredTeslaEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerTriggeredTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
    }

    public class PlayerInteractingScp330EventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingScp330EventArgs(Player player, int uses, CandyKindID candyType) =>
            (Player, Uses, CandyType) = (player, uses, candyType);
        public Player Player { get; }
        public int Uses { get; }
        public CandyKindID CandyType { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Only when the door moved.</summary>
    public class PlayerInteractedDoorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedDoorEventArgs(Player player, Door door, bool canOpen) =>
            (Player, Door, CanOpen) = (player, door, canOpen);
        public Player Player { get; }
        public Door Door { get; }
        public bool CanOpen { get; }
    }

    public class PlayerInteractedElevatorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedElevatorEventArgs(Player player, Elevator elevator) =>
            (Player, Elevator) = (player, elevator);
        public Player Player { get; }
        public Elevator Elevator { get; }
    }

    /// <summary>Only when the chamber moved. The locker is never a <see cref="PedestalLocker"/> here.</summary>
    public class PlayerInteractedLockerEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedLockerEventArgs(Player player, Locker locker, LockerChamber chamber, bool canOpen) =>
            (Player, Locker, Chamber, CanOpen) = (player, locker, chamber, canOpen);
        public Player Player { get; }
        public Locker Locker { get; }
        public LockerChamber Chamber { get; }
        public bool CanOpen { get; }
    }

    public class PlayerOpenedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerOpenedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerClosedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerClosedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerActivatedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerActivatedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerDeactivatedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDeactivatedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerUnlockedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnlockedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerUnlockedWarheadButtonEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnlockedWarheadButtonEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerInteractedWarheadLeverEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedWarheadLeverEventArgs(Player player, bool enabled) =>
            (Player, Enabled) = (player, enabled);
        public Player Player { get; }
        public bool Enabled { get; }
    }

    public class PlayerChangedSpectatorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedSpectatorEventArgs(Player player, Player? oldTarget, Player? newTarget) =>
            (Player, OldTarget, NewTarget) = (player, oldTarget, newTarget);
        public Player Player { get; }
        public Player? OldTarget { get; }
        public Player? NewTarget { get; }
    }

    /// <summary>Looked for ten times a second.</summary>
    public class PlayerRoomChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerRoomChangedEventArgs(Player player, Room? oldRoom, Room? newRoom) =>
            (Player, OldRoom, NewRoom) = (player, oldRoom, newRoom);
        public Player Player { get; }
        public Room? OldRoom { get; }
        public Room? NewRoom { get; }
    }

    /// <summary>Looked for ten times a second.</summary>
    public class PlayerZoneChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerZoneChangedEventArgs(Player player, FacilityZone oldZone, FacilityZone newZone) =>
            (Player, OldZone, NewZone) = (player, oldZone, newZone);
        public Player Player { get; }
        public FacilityZone OldZone { get; }
        public FacilityZone NewZone { get; }
    }
}

namespace LabApi.Events.Arguments.ServerEvents
{
    using Interfaces;

    /// <summary>Refused, it is asked again as long as the round could end.</summary>
    public class RoundEndingEventArgs : EventArgs, ICancellableEvent
    {
        internal RoundEndingEventArgs(RoundSummary.LeadingTeam leadingTeam) => LeadingTeam = leadingTeam;
        public RoundSummary.LeadingTeam LeadingTeam { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Before the server has chosen the roles.</summary>
    public class WaveRespawningEventArgs : EventArgs, ICancellableEvent
    {
        internal WaveRespawningEventArgs(RespawnWave wave) => Wave = wave;
        public RespawnWave Wave { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class WaveRespawnedEventArgs : EventArgs
    {
        internal WaveRespawnedEventArgs(RespawnWave wave, IReadOnlyList<Player> players) =>
            (Wave, Players) = (wave, players);
        public RespawnWave Wave { get; }
        public IReadOnlyList<Player> Players { get; }
    }

    public class ProjectileExplodedEventArgs : EventArgs, IPlayerEvent
    {
        internal ProjectileExplodedEventArgs(TimedGrenadeProjectile timedGrenade, Player? player) =>
            (TimedGrenade, Player) = (timedGrenade, player);
        public TimedGrenadeProjectile TimedGrenade { get; }
        public Player? Player { get; }
        public Vector3 Position => TimedGrenade.Position;
        public TimedGrenadeProjectile Projectile => TimedGrenade;
    }

    public class LczDecontaminationAnnouncedEventArgs : EventArgs
    {
        internal LczDecontaminationAnnouncedEventArgs(int phase) => Phase = phase;
        public int Phase { get; }
    }

    public class GeneratorActivatedEventArgs : EventArgs
    {
        internal GeneratorActivatedEventArgs(Generator generator) => Generator = generator;
        public Generator Generator { get; }
    }
}

namespace LabApi.Events.Arguments.WarheadEvents
{
    using Interfaces;

    /// <summary>The player is the server when nobody pressed the button.</summary>
    public class WarheadStartingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal WarheadStartingEventArgs(bool isAutomatic, Player? player) =>
            (IsAutomatic, Player) = (isAutomatic, player);
        public bool IsAutomatic { get; }
        public Player? Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class WarheadStartedEventArgs : EventArgs, IPlayerEvent
    {
        internal WarheadStartedEventArgs(bool isAutomatic, Player? player) =>
            (IsAutomatic, Player) = (isAutomatic, player);
        public bool IsAutomatic { get; }
        public Player? Player { get; }
    }

    public class WarheadStoppingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal WarheadStoppingEventArgs(Player? player) => Player = player;
        public Player? Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class WarheadStoppedEventArgs : EventArgs, IPlayerEvent
    {
        internal WarheadStoppedEventArgs(Player? player) => Player = player;
        public Player? Player { get; }
    }
}

namespace LabApi.Events.Arguments.Scp914Events
{
    using Interfaces;

    public class Scp914ActivatedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp914ActivatedEventArgs(Scp914KnobSetting knobSetting, Player player) =>
            (KnobSetting, Player) = (knobSetting, player);
        public Scp914KnobSetting KnobSetting { get; }
        public Player Player { get; }
    }

    public class Scp914KnobChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp914KnobChangedEventArgs(Scp914KnobSetting oldKnobSetting, Scp914KnobSetting knobSetting, Player player) =>
            (OldKnobSetting, KnobSetting, Player) = (oldKnobSetting, knobSetting, player);
        public Scp914KnobSetting OldKnobSetting { get; }
        public Scp914KnobSetting KnobSetting { get; }
        public Player Player { get; }
    }
}

namespace LabApi.Events.Arguments.Scp049Events
{
    using Interfaces;

    public class Scp049ResurrectedBodyEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049ResurrectedBodyEventArgs(Player target, Player player) =>
            (Target, Player) = (target, player);
        public Player Target { get; }
        public Player Player { get; }
    }
}
