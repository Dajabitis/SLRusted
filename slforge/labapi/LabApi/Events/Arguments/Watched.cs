using InventorySystem.Items;
using LabApi.Features.Wrappers;

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    public class PlayerAimedWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerAimedWeaponEventArgs(Player player, FirearmItem firearmItem, bool aiming) =>
            (Player, FirearmItem, Aiming) = (player, firearmItem, aiming);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public bool Aiming { get; }
    }

    public class PlayerInteractedToyEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedToyEventArgs(Player player, InteractableToy interactable) =>
            (Player, Interactable) = (player, interactable);
        public Player Player { get; }
        public InteractableToy Interactable { get; }
    }

    public class PlayerSearchedToyEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSearchedToyEventArgs(Player player, InteractableToy interactable) =>
            (Player, Interactable) = (player, interactable);
        public Player Player { get; }
        public InteractableToy Interactable { get; }
    }

    public class PlayerChangedNicknameEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedNicknameEventArgs(Player player, string? oldNickname, string? newNickname) =>
            (Player, OldNickname, NewNickname) = (player, oldNickname, newNickname);
        public Player Player { get; }
        /// <summary>Null when there was none besides the one of the account.</summary>
        public string? OldNickname { get; }
        public string? NewNickname { get; }
    }

    public class PlayerFlippedCoinEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerFlippedCoinEventArgs(Player player, CoinItem coinItem, bool isTails) =>
            (Player, CoinItem, IsTails) = (player, coinItem, isTails);
        public Player Player { get; }
        public CoinItem CoinItem { get; }
        public bool IsTails { get; }
    }

    public class PlayerEnteredHazardEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerEnteredHazardEventArgs(Player player, Hazard hazard) =>
            (Player, Hazard) = (player, hazard);
        public Player Player { get; }
        public Hazard Hazard { get; }
    }

    public class PlayerLeftHazardEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerLeftHazardEventArgs(Player player, Hazard hazard) =>
            (Player, Hazard) = (player, hazard);
        public Player Player { get; }
        public Hazard Hazard { get; }
    }
}

namespace LabApi.Events.Arguments.ScpEvents
{
    using Interfaces;

    public class ScpHumeShieldBrokenEventArgs : EventArgs, IPlayerEvent
    {
        internal ScpHumeShieldBrokenEventArgs(Player player) =>
            Player = player;
        public Player Player { get; }
    }
}

namespace LabApi.Events.Arguments.Scp0492Events
{
    using Interfaces;

    public class Scp0492StartedConsumingCorpseEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp0492StartedConsumingCorpseEventArgs(Player player, Ragdoll ragdoll) =>
            (Player, Ragdoll) = (player, ragdoll);
        public Player Player { get; }
        public Ragdoll Ragdoll { get; }
    }

    public class Scp0492ConsumedCorpseEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp0492ConsumedCorpseEventArgs(Player player, Ragdoll ragdoll) =>
            (Player, Ragdoll) = (player, ragdoll);
        public Player Player { get; }
        public Ragdoll Ragdoll { get; }
    }
}

namespace LabApi.Events.Arguments.Scp049Events
{
    using Interfaces;

    public class Scp049SenseLostTargetEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049SenseLostTargetEventArgs(Player player, Player? target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player? Target { get; }
    }

    public class Scp049SenseKilledTargetEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049SenseKilledTargetEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }
}

namespace LabApi.Events.Arguments.Scp079Events
{
    using Interfaces;

    public class Scp079AuxChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079AuxChangedEventArgs(Player player, float previousAux, float newAux) =>
            (Player, PreviousAux, NewAux) = (player, previousAux, newAux);
        public Player Player { get; }
        public float PreviousAux { get; }
        public float NewAux { get; }
    }

    public class Scp079LeveledUpEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079LeveledUpEventArgs(Player player, int tier) =>
            (Player, Tier) = (player, tier);
        public Player Player { get; }
        /// <summary>From 1.</summary>
        public int Tier { get; }
    }

    public class Scp079MapToggledEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079MapToggledEventArgs(Player player, bool active) =>
            (Player, Active) = (player, active);
        public Player Player { get; }
        public bool Active { get; }
    }
}

namespace LabApi.Events.Arguments.Scp096Events
{
    using Interfaces;

    public class Scp096ChangedStateEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096ChangedStateEventArgs(Player player, PlayerRoles.PlayableScps.Scp096.Scp096RageState state) =>
            (Player, State) = (player, state);
        public Player Player { get; }
        public PlayerRoles.PlayableScps.Scp096.Scp096RageState State { get; }
    }
}

namespace LabApi.Events.Arguments.Scp106Events
{
    using Interfaces;

    public class Scp106ChangedVigorEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106ChangedVigorEventArgs(Player player, float oldValue, float value) =>
            (Player, OldValue, Value) = (player, oldValue, value);
        public Player Player { get; }
        public float OldValue { get; }
        public float Value { get; }
    }

    public class Scp106ChangedSubmersionStatusEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106ChangedSubmersionStatusEventArgs(Player player, bool isSubmerging) =>
            (Player, IsSubmerging) = (player, isSubmerging);
        public Player Player { get; }
        public bool IsSubmerging { get; }
    }
}

namespace LabApi.Events.Arguments.Scp914Events
{
    using Interfaces;

    public class Scp914ProcessedPickupEventArgs : EventArgs
    {
        internal Scp914ProcessedPickupEventArgs(ItemType oldItemType, UnityEngine.Vector3 newPosition, global::Scp914.Scp914KnobSetting knobSetting, Pickup? pickup) =>
            (OldItemType, NewPosition, KnobSetting, Pickup) = (oldItemType, newPosition, knobSetting, pickup);
        public ItemType OldItemType { get; }
        public UnityEngine.Vector3 NewPosition { get; }
        public global::Scp914.Scp914KnobSetting KnobSetting { get; }
        /// <summary>Null when it was destroyed.</summary>
        public Pickup? Pickup { get; }
    }

    public class Scp914ProcessedInventoryItemEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp914ProcessedInventoryItemEventArgs(ItemType oldItemType, Item item, global::Scp914.Scp914KnobSetting knobSetting, Player player) =>
            (OldItemType, Item, KnobSetting, Player) = (oldItemType, item, knobSetting, player);
        public ItemType OldItemType { get; }
        public Item Item { get; }
        public global::Scp914.Scp914KnobSetting KnobSetting { get; }
        public Player Player { get; }
    }
}

namespace LabApi.Events.Arguments.ServerEvents
{
    using Interfaces;

    public class MapGeneratedEventArgs : EventArgs
    {
        internal MapGeneratedEventArgs(int seed) =>
            Seed = seed;
        public int Seed { get; }
    }

    public class PickupCreatedEventArgs : EventArgs
    {
        internal PickupCreatedEventArgs(Pickup pickup) =>
            Pickup = pickup;
        public Pickup Pickup { get; }
    }

    public class PickupDestroyedEventArgs : EventArgs
    {
        internal PickupDestroyedEventArgs(Pickup pickup) =>
            Pickup = pickup;
        public Pickup Pickup { get; }
    }

    public class DoorLockChangedEventArgs : EventArgs
    {
        internal DoorLockChangedEventArgs(Door door, Interactables.Interobjects.DoorUtils.DoorLockReason prevLockReason, Interactables.Interobjects.DoorUtils.DoorLockReason lockReason) =>
            (Door, PrevLockReason, LockReason) = (door, prevLockReason, lockReason);
        public Door Door { get; }
        public Interactables.Interobjects.DoorUtils.DoorLockReason PrevLockReason { get; }
        public Interactables.Interobjects.DoorUtils.DoorLockReason LockReason { get; }
    }

    public class ElevatorSequenceChangedEventArgs : EventArgs
    {
        internal ElevatorSequenceChangedEventArgs(Elevator elevator, Interactables.Interobjects.ElevatorChamber.ElevatorSequence oldSequence, Interactables.Interobjects.ElevatorChamber.ElevatorSequence newSequence) =>
            (Elevator, OldSequence, NewSequence) = (elevator, oldSequence, newSequence);
        public Elevator Elevator { get; }
        public Interactables.Interobjects.ElevatorChamber.ElevatorSequence OldSequence { get; }
        public Interactables.Interobjects.ElevatorChamber.ElevatorSequence NewSequence { get; }
    }

    public class ModifiedFactionInfluenceEventArgs : EventArgs
    {
        internal ModifiedFactionInfluenceEventArgs(PlayerRoles.Faction faction, float influence) =>
            (Faction, Influence) = (faction, influence);
        public PlayerRoles.Faction Faction { get; }
        /// <summary>All of it, not what was added.</summary>
        public float Influence { get; }
    }

    public class WaveTeamSelectedEventArgs : EventArgs
    {
        internal WaveTeamSelectedEventArgs(RespawnWave wave) =>
            Wave = wave;
        public RespawnWave Wave { get; }
    }

    public class CassieQueuedAnnouncementEventArgs : EventArgs
    {
        internal CassieQueuedAnnouncementEventArgs(global::Cassie.CassieAnnouncement announcement) =>
            Announcement = announcement;
        public global::Cassie.CassieAnnouncement Announcement { get; }
    }
}
