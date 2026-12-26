using Cassie;
using InventorySystem.Items;
using LabApi.Features.Wrappers;
using MapGeneration;
using MapGeneration.Distributors;
using PlayerRoles;
using PlayerRoles.PlayableScps.Scp939;
using Scp914;
using UnityEngine;
using Camera = LabApi.Features.Wrappers.Camera;
using RadioRangeLevel = InventorySystem.Items.Radio.RadioMessages.RadioRangeLevel;

// What a player or an SCP is about to do, and right after it has been done.

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    /// <summary>Another type than the one asked for is not dropped.</summary>
    public class PlayerDroppingAmmoEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDroppingAmmoEventArgs(Player player, ItemType type, int amount) =>
            (Player, Type, Amount) = (player, type, amount);
        public Player Player { get; }
        public ItemType Type { get; }
        public int Amount { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Once for each box.</summary>
    public class PlayerDroppedAmmoEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDroppedAmmoEventArgs(Player player, ItemType type, int amount, AmmoPickup ammoPickup) =>
            (Player, Type, Amount, AmmoPickup) = (player, type, amount, ammoPickup);
        public Player Player { get; }
        public ItemType Type { get; }
        public int Amount { get; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
    }

    /// <summary>Of any pickup. For ammo and armor <c>SearchingAmmo</c> and <c>SearchingArmor</c> come as well.</summary>
    public class PlayerSearchingPickupEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerSearchingPickupEventArgs(Player player, Pickup pickup) =>
            (Player, Pickup) = (player, pickup);
        public Player Player { get; }
        public Pickup Pickup { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Comes before the server knows whether the player may have it.</summary>
    public class PlayerSearchedPickupEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSearchedPickupEventArgs(Player player, Pickup pickup) =>
            (Player, Pickup) = (player, pickup);
        public Player Player { get; }
        public Pickup Pickup { get; }
    }

    public class PlayerSearchingAmmoEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerSearchingAmmoEventArgs(Player player, AmmoPickup ammoPickup) =>
            (Player, AmmoPickup) = (player, ammoPickup);
        public Player Player { get; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerSearchedAmmoEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSearchedAmmoEventArgs(Player player, AmmoPickup ammoPickup) =>
            (Player, AmmoPickup) = (player, ammoPickup);
        public Player Player { get; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
    }

    public class PlayerSearchingArmorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerSearchingArmorEventArgs(Player player, BodyArmorPickup bodyArmorPickup) =>
            (Player, BodyArmorPickup) = (player, bodyArmorPickup);
        public Player Player { get; }
        public BodyArmorPickup BodyArmorPickup { get; }
        public Pickup Pickup => BodyArmorPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerSearchedArmorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSearchedArmorEventArgs(Player player, BodyArmorPickup bodyArmorPickup) =>
            (Player, BodyArmorPickup) = (player, bodyArmorPickup);
        public Player Player { get; }
        public BodyArmorPickup BodyArmorPickup { get; }
        public Pickup Pickup => BodyArmorPickup;
    }

    /// <summary>What the player does not take stays in the box.</summary>
    public class PlayerPickingUpAmmoEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpAmmoEventArgs(Player player, ItemType ammoType, ushort ammoAmount, AmmoPickup ammoPickup) =>
            (Player, AmmoType, AmmoAmount, AmmoPickup) = (player, ammoType, ammoAmount, ammoPickup);
        public Player Player { get; }
        public ItemType AmmoType { get; }
        public ushort AmmoAmount { get; set; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerPickedUpAmmoEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpAmmoEventArgs(Player player, ItemType ammoType, ushort ammoAmount, AmmoPickup? ammoPickup) =>
            (Player, AmmoType, AmmoAmount, AmmoPickup) = (player, ammoType, ammoAmount, ammoPickup);
        public Player Player { get; }
        public ItemType AmmoType { get; }
        public ushort AmmoAmount { get; }
        public AmmoPickup? AmmoPickup { get; }
        public Pickup? Pickup => AmmoPickup;
    }

    public class PlayerPickingUpArmorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpArmorEventArgs(Player player, BodyArmorPickup bodyArmorPickup) =>
            (Player, BodyArmorPickup) = (player, bodyArmorPickup);
        public Player Player { get; }
        public BodyArmorPickup BodyArmorPickup { get; }
        public Pickup Pickup => BodyArmorPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerPickedUpArmorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpArmorEventArgs(Player player, BodyArmorItem? bodyArmorItem) =>
            (Player, BodyArmorItem) = (player, bodyArmorItem);
        public Player Player { get; }
        public BodyArmorItem? BodyArmorItem { get; }
        public Item? Item => BodyArmorItem;
    }

    public class PlayerPickingUpScp330EventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpScp330EventArgs(Player player, Scp330Pickup candyPickup) =>
            (Player, CandyPickup) = (player, candyPickup);
        public Player Player { get; }
        public Scp330Pickup CandyPickup { get; }
        public Pickup Pickup => CandyPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerPickedUpScp330EventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpScp330EventArgs(Player player, Scp330Pickup candyPickup, Scp330Item? candyItem) =>
            (Player, CandyPickup, CandyItem) = (player, candyPickup, candyItem);
        public Player Player { get; }
        public Scp330Pickup CandyPickup { get; }
        public Scp330Item? CandyItem { get; }
        public Pickup Pickup => CandyPickup;
        public Item? Item => CandyItem;
    }

    public class PlayerTogglingRadioEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingRadioEventArgs(Player player, RadioItem radioItem, bool newState) =>
            (Player, RadioItem, NewState) = (player, radioItem, newState);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public bool NewState { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerChangingRadioRangeEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerChangingRadioRangeEventArgs(Player player, RadioItem radioItem, RadioRangeLevel range) =>
            (Player, RadioItem, Range) = (player, radioItem, range);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public RadioRangeLevel Range { get; set; }
        public Item Radio => RadioItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerChangedRadioRangeEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedRadioRangeEventArgs(Player player, RadioItem radioItem, RadioRangeLevel range) =>
            (Player, RadioItem, Range) = (player, radioItem, range);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public RadioRangeLevel Range { get; }
        public Item Radio => RadioItem;
    }

    public class PlayerTogglingFlashlightEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingFlashlightEventArgs(Player player, LightItem lightItem, bool newState) =>
            (Player, LightItem, NewState) = (player, lightItem, newState);
        public Player Player { get; }
        public LightItem LightItem { get; }
        public bool NewState { get; set; }
        public Item Item => LightItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerToggledFlashlightEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledFlashlightEventArgs(Player player, LightItem lightItem, bool newState) =>
            (Player, LightItem, NewState) = (player, lightItem, newState);
        public Player Player { get; }
        public LightItem LightItem { get; }
        public bool NewState { get; }
        public Item Item => LightItem;
    }

    public class PlayerTogglingWeaponFlashlightEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingWeaponFlashlightEventArgs(Player player, FirearmItem firearmItem, bool newState) =>
            (Player, FirearmItem, NewState) = (player, firearmItem, newState);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public bool NewState { get; set; }
        public Item Item => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerToggledWeaponFlashlightEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledWeaponFlashlightEventArgs(Player player, FirearmItem firearmItem, bool newState) =>
            (Player, FirearmItem, NewState) = (player, firearmItem, newState);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public bool NewState { get; }
        public Item Item => FirearmItem;
    }

    /// <summary>At a workstation. The server makes the code valid.</summary>
    public class PlayerChangingAttachmentsEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerChangingAttachmentsEventArgs(Player player, FirearmItem firearmItem, uint oldAttachments, uint newAttachments) =>
            (Player, FirearmItem, OldAttachments, NewAttachments) = (player, firearmItem, oldAttachments, newAttachments);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public uint OldAttachments { get; }
        public uint NewAttachments { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerChangedAttachmentsEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedAttachmentsEventArgs(Player player, FirearmItem firearmItem, uint oldAttachments, uint newAttachments) =>
            (Player, FirearmItem, OldAttachments, NewAttachments) = (player, firearmItem, oldAttachments, newAttachments);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public uint OldAttachments { get; }
        public uint NewAttachments { get; }
    }

    public class PlayerDryFiringWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDryFiringWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Only when the elevator would move.</summary>
    public class PlayerInteractingElevatorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingElevatorEventArgs(Player player, Elevator elevator) =>
            (Player, Elevator) = (player, elevator);
        public Player Player { get; }
        public Elevator Elevator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Only when something would change. The lock has <c>UnlockingGenerator</c>.</summary>
    public class PlayerInteractingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingGeneratorEventArgs(Player player, Generator generator, GeneratorBase.GeneratorColliderId colliderId) =>
            (Player, Generator, ColliderId) = (player, generator, colliderId);
        public Player Player { get; }
        public Generator Generator { get; }
        public GeneratorBase.GeneratorColliderId ColliderId { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerInteractedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedGeneratorEventArgs(Player player, Generator generator, GeneratorBase.GeneratorColliderId colliderId) =>
            (Player, Generator, ColliderId) = (player, generator, colliderId);
        public Player Player { get; }
        public Generator Generator { get; }
        public GeneratorBase.GeneratorColliderId ColliderId { get; }
    }

    public class PlayerOpeningGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerOpeningGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerClosingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerClosingGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerActivatingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerActivatingGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerDeactivatingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDeactivatingGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>The lever has two places: setting another one leaves it where it is.</summary>
    public class PlayerInteractingWarheadLeverEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingWarheadLeverEventArgs(Player player, bool enabled) =>
            (Player, Enabled) = (player, enabled);
        public Player Player { get; }
        public bool Enabled { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Only for players who may use it.</summary>
    public class PlayerTogglingNoclipEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingNoclipEventArgs(Player player, bool newNoclipState) =>
            (Player, NewNoclipState) = (player, newNoclipState);
        public Player Player { get; }
        public bool NewNoclipState { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerToggledNoclipEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledNoclipEventArgs(Player player, bool isNoclipping) =>
            (Player, IsNoclipping) = (player, isNoclipping);
        public Player Player { get; }
        public bool IsNoclipping { get; }
    }

    /// <summary>Refused or without the spawn point, the player stays where they were.</summary>
    public class PlayerSpawningEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerSpawningEventArgs(Player player, PlayerRoleBase role, bool useSpawnPoint, Vector3 spawnLocation, float horizontalRotation) =>
            (Player, Role, UseSpawnPoint, SpawnLocation, HorizontalRotation) = (player, role, useSpawnPoint, spawnLocation, horizontalRotation);
        public Player Player { get; }
        public PlayerRoleBase Role { get; }
        public bool UseSpawnPoint { get; set; }
        public Vector3 SpawnLocation { get; set; }
        public float HorizontalRotation { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>When a plugin changes it, the player gets it on the next frame.</summary>
    public class PlayerReceivingLoadoutEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerReceivingLoadoutEventArgs(Player player, List<ItemType> items, Dictionary<ItemType, ushort> ammo, bool inventoryReset) =>
            (Player, Items, Ammo, InventoryReset) = (player, items, ammo, inventoryReset);
        public Player Player { get; }
        public List<ItemType> Items { get; }
        public Dictionary<ItemType, ushort> Ammo { get; }
        public bool InventoryReset { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerReceivedLoadoutEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerReceivedLoadoutEventArgs(Player player, List<ItemType> items, Dictionary<ItemType, ushort> ammo, bool inventoryReset) =>
            (Player, Items, Ammo, InventoryReset) = (player, items, ammo, inventoryReset);
        public Player Player { get; }
        public List<ItemType> Items { get; }
        public Dictionary<ItemType, ushort> Ammo { get; }
        public bool InventoryReset { get; }
    }

    /// <summary>Of the Remote Admin and the console.</summary>
    /// <summary>A report to the staff of this server.</summary>
    public class PlayerReportingPlayerEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerReportingPlayerEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerReportedPlayerEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerReportedPlayerEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; }
    }

    /// <summary>A report to Northwood.</summary>
    public class PlayerReportingCheaterEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerReportingCheaterEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerReportedCheaterEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerReportedCheaterEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; }
    }

    public class PlayerKickingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerKickingEventArgs(Player player, Player? issuer, string reason) =>
            (Player, Issuer, Reason) = (player, issuer, reason);
        public Player Player { get; }
        public Player? Issuer { get; }
        public string Reason { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerKickedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerKickedEventArgs(Player player, Player? issuer, string reason) =>
            (Player, Issuer, Reason) = (player, issuer, reason);
        public Player Player { get; }
        public Player? Issuer { get; }
        public string Reason { get; }
    }

    /// <summary>The duration is in seconds. Not for players who are not there.</summary>
    public class PlayerBanningEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerBanningEventArgs(Player? player, string playerId, Player? issuer, string reason, long duration) =>
            (Player, PlayerId, Issuer, Reason, Duration) = (player, playerId, issuer, reason, duration);
        public Player? Player { get; }
        public string PlayerId { get; }
        public Player? Issuer { get; }
        public string Reason { get; set; }
        public long Duration { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerBannedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerBannedEventArgs(Player? player, string playerId, Player? issuer, string reason, long duration) =>
            (Player, PlayerId, Issuer, Reason, Duration) = (player, playerId, issuer, reason, duration);
        public Player? Player { get; }
        public string PlayerId { get; }
        public Player? Issuer { get; }
        public string Reason { get; }
        public long Duration { get; }
    }

    public class PlayerMutingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerMutingEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerMutedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerMutedEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
    }

    public class PlayerUnmutingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerUnmutingEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnmutedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnmutedEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
    }
}

namespace LabApi.Events.Arguments.ServerEvents
{
    using Interfaces;

    /// <summary>Its text is final. Refused, nobody hears it.</summary>
    public class CassiePlayingAnnouncementEventArgs : EventArgs, ICancellableEvent
    {
        internal CassiePlayingAnnouncementEventArgs(CassieAnnouncement announcement) => Announcement = announcement;
        public CassieAnnouncement Announcement { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class CassiePlayedAnnouncementEventArgs : EventArgs
    {
        internal CassiePlayedAnnouncementEventArgs(CassieAnnouncement announcement) => Announcement = announcement;
        public CassieAnnouncement Announcement { get; }
    }
}

namespace LabApi.Events.Arguments.Scp049Events
{
    using Interfaces;

    public class Scp049AttackingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp049AttackingEventArgs(Player player, Player target, bool instantKill) =>
            (Player, Target, InstantKill) = (player, target, instantKill);
        public Player Player { get; }
        public Player Target { get; }
        public bool InstantKill { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp049AttackedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049AttackedEventArgs(Player player, Player target, bool instantKill) =>
            (Player, Target, InstantKill) = (player, target, instantKill);
        public Player Player { get; }
        public Player Target { get; }
        public bool InstantKill { get; }
    }

    public class Scp049UsingSenseEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp049UsingSenseEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp049UsedSenseEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049UsedSenseEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp049UsingDoctorsCallEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp049UsingDoctorsCallEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp049UsedDoctorsCallEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049UsedDoctorsCallEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }
}

namespace LabApi.Events.Arguments.Scp079Events
{
    using Interfaces;

    public class Scp079ChangingCameraEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079ChangingCameraEventArgs(Player player, Camera camera) =>
            (Player, Camera) = (player, camera);
        public Player Player { get; }
        public Camera Camera { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079ChangedCameraEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079ChangedCameraEventArgs(Player player, Camera camera) =>
            (Player, Camera) = (player, camera);
        public Player Player { get; }
        public Camera Camera { get; }
    }

    public class Scp079BlackingOutRoomEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079BlackingOutRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079BlackedOutRoomEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079BlackedOutRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
    }

    public class Scp079BlackingOutZoneEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079BlackingOutZoneEventArgs(Player player, FacilityZone zone) =>
            (Player, Zone) = (player, zone);
        public Player Player { get; }
        public FacilityZone Zone { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079BlackedOutZoneEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079BlackedOutZoneEventArgs(Player player, FacilityZone zone) =>
            (Player, Zone) = (player, zone);
        public Player Player { get; }
        public FacilityZone Zone { get; }
    }

    public class Scp079LockingDownRoomEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079LockingDownRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079LockedDownRoomEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079LockedDownRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
    }

    public class Scp079LockingDoorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079LockingDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079LockedDoorEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079LockedDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
    }

    public class Scp079UnlockingDoorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079UnlockingDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079UnlockedDoorEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079UnlockedDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
    }

    public class Scp079UsingTeslaEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079UsingTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079UsedTeslaEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079UsedTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
    }
}

namespace LabApi.Events.Arguments.Scp096Events
{
    using Interfaces;

    public class Scp096AddedTargetEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096AddedTargetEventArgs(Player player, Player target, bool wasLooking) =>
            (Player, Target, WasLooking) = (player, target, wasLooking);
        public Player Player { get; }
        public Player Target { get; }
        public bool WasLooking { get; }
    }

    public class Scp096ChargingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp096ChargingEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp096ChargedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096ChargedEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class Scp096PryingGateEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp096PryingGateEventArgs(Player player, Gate gate) =>
            (Player, Gate) = (player, gate);
        public Player Player { get; }
        public Gate Gate { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp096PriedGateEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096PriedGateEventArgs(Player player, Gate gate) =>
            (Player, Gate) = (player, gate);
        public Player Player { get; }
        public Gate Gate { get; }
    }

    public class Scp096TryingNotToCryEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp096TryingNotToCryEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp096TriedNotToCryEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096TriedNotToCryEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }
}

namespace LabApi.Events.Arguments.Scp106Events
{
    using Interfaces;

    public class Scp106AttackingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp106AttackingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp106AttackedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106AttackedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp106ChangingStalkModeEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp106ChangingStalkModeEventArgs(Player player, bool isStalkActive) =>
            (Player, IsStalkActive) = (player, isStalkActive);
        public Player Player { get; }
        public bool IsStalkActive { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp106ChangedStalkModeEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106ChangedStalkModeEventArgs(Player player, bool isStalkActive) =>
            (Player, IsStalkActive) = (player, isStalkActive);
        public Player Player { get; }
        public bool IsStalkActive { get; }
    }

    public class Scp106UsingHunterAtlasEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp106UsingHunterAtlasEventArgs(Player player, Vector3 destinationPosition) =>
            (Player, DestinationPosition) = (player, destinationPosition);
        public Player Player { get; }
        public Vector3 DestinationPosition { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp106UsedHunterAtlasEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106UsedHunterAtlasEventArgs(Player player, Vector3 originalPosition) =>
            (Player, OriginalPosition) = (player, originalPosition);
        public Player Player { get; }
        public Vector3 OriginalPosition { get; }
    }
}

namespace LabApi.Events.Arguments.Scp173Events
{
    using Interfaces;

    public class Scp173BreakneckSpeedChangingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173BreakneckSpeedChangingEventArgs(Player player, bool active) =>
            (Player, Active) = (player, active);
        public Player Player { get; }
        public bool Active { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173BreakneckSpeedChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173BreakneckSpeedChangedEventArgs(Player player, bool active) =>
            (Player, Active) = (player, active);
        public Player Player { get; }
        public bool Active { get; }
    }

    public class Scp173CreatingTantrumEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173CreatingTantrumEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173CreatedTantrumEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173CreatedTantrumEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class Scp173SnappingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173SnappingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173SnappedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173SnappedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp173TeleportingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173TeleportingEventArgs(Player player, Vector3 position) =>
            (Player, Position) = (player, position);
        public Player Player { get; }
        public Vector3 Position { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173TeleportedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173TeleportedEventArgs(Player player, Vector3 position) =>
            (Player, Position) = (player, position);
        public Player Player { get; }
        public Vector3 Position { get; }
    }
}

namespace LabApi.Events.Arguments.Scp939Events
{
    using Interfaces;

    /// <summary>Once for each player that is hit.</summary>
    public class Scp939AttackingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp939AttackingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp939AttackedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp939AttackedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp939CreatingAmnesticCloudEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp939CreatingAmnesticCloudEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp939CreatedAmnesticCloudEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp939CreatedAmnesticCloudEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    /// <summary>Only when it jumps.</summary>
    public class Scp939LungingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp939LungingEventArgs(Player player, Scp939LungeState lungeState) =>
            (Player, LungeState) = (player, lungeState);
        public Player Player { get; }
        public Scp939LungeState LungeState { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Only when it jumps.</summary>
    public class Scp939LungedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp939LungedEventArgs(Player player, Scp939LungeState lungeState) =>
            (Player, LungeState) = (player, lungeState);
        public Player Player { get; }
        public Scp939LungeState LungeState { get; }
    }
}

namespace LabApi.Events.Arguments.Scp3114Events
{
    using Interfaces;

    public class Scp3114DisguisingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114DisguisingEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>When it starts to put the disguise on.</summary>
    public class Scp3114DisguisedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114DisguisedEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    /// <summary>Not when a disguise runs out.</summary>
    public class Scp3114RevealingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114RevealingEventArgs(Player player, bool forced) =>
            (Player, Forced) = (player, forced);
        public Player Player { get; }
        public bool Forced { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp3114RevealedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114RevealedEventArgs(Player player, bool forced) =>
            (Player, Forced) = (player, forced);
        public Player Player { get; }
        public bool Forced { get; }
    }

    public class Scp3114StrangleStartingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114StrangleStartingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp3114StrangleStartedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114StrangleStartedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp3114StartingDanceEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114StartingDanceEventArgs(Player player, byte danceId) =>
            (Player, DanceId) = (player, danceId);
        public Player Player { get; }
        public byte DanceId { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp3114StartedDanceEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114StartedDanceEventArgs(Player player, byte danceId) =>
            (Player, DanceId) = (player, danceId);
        public Player Player { get; }
        public byte DanceId { get; }
    }
}

namespace LabApi.Events.Arguments.Scp914Events
{
    using Interfaces;

    public class Scp914ActivatingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp914ActivatingEventArgs(Player player, Scp914KnobSetting knobSetting) =>
            (Player, KnobSetting) = (player, knobSetting);
        public Player Player { get; }
        public Scp914KnobSetting KnobSetting { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp914KnobChangingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp914KnobChangingEventArgs(Player player, Scp914KnobSetting oldKnobSetting, Scp914KnobSetting knobSetting) =>
            (Player, OldKnobSetting, KnobSetting) = (player, oldKnobSetting, knobSetting);
        public Player Player { get; }
        public Scp914KnobSetting OldKnobSetting { get; }
        public Scp914KnobSetting KnobSetting { get; set; }
        public bool IsAllowed { get; set; } = true;
    }
}
