using CustomPlayerEffects;
using LabApi.Features.Wrappers;
using PlayerRoles;
using PlayerStatsSystem;
using UnityEngine;

namespace LabApi.Events.Arguments.Interfaces
{
    public interface IPlayerEvent
    {
        Player? Player { get; }
    }

    public interface ICancellableEvent
    {
        bool IsAllowed { get; set; }
    }

    /// <summary>A player uses something that may need a keycard.</summary>
    internal interface IAccessEvent : IPlayerEvent, ICancellableEvent
    {
        bool CanOpen { get; }
    }
}

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    public class PlayerJoinedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerJoinedEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerLeftEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerLeftEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerChangedRoleEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedRoleEventArgs(Player player, RoleTypeId oldRole, RoleTypeId newRole, RoleChangeReason reason, RoleSpawnFlags flags)
        {
            Player = player;
            OldRole = oldRole;
            NewRole = new PlayerRoleBase(newRole);
            ChangeReason = reason;
            SpawnFlags = flags;
        }

        public Player Player { get; }
        public RoleTypeId OldRole { get; }
        public PlayerRoleBase NewRole { get; }
        public RoleChangeReason ChangeReason { get; }
        public RoleSpawnFlags SpawnFlags { get; }
    }

    /// <summary>Comes right after <see cref="PlayerChangedRoleEventArgs"/>, for roles with a body.</summary>
    public class PlayerSpawnedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSpawnedEventArgs(Player player, RoleTypeId role, bool useSpawnPoint)
        {
            (Player, Role) = (player, new PlayerRoleBase(role));
            (UseSpawnPoint, SpawnLocation) = (useSpawnPoint, player.Position);
        }

        public Player Player { get; }
        public PlayerRoleBase Role { get; }
        public bool UseSpawnPoint { get; }
        public Vector3 SpawnLocation { get; }
    }

    public class PlayerInteractingDoorEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerInteractingDoorEventArgs(Player player, Door door, bool canOpen) => (Player, Door, CanOpen) = (player, door, canOpen);
        public Player Player { get; }
        public Door Door { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerInteractingLockerEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerInteractingLockerEventArgs(Player player, Locker locker, LockerChamber chamber, bool canOpen)
        {
            (Player, CanOpen) = (player, canOpen);
            (Locker, Chamber) = (locker, chamber);
        }

        public Player Player { get; }
        public Locker Locker { get; }
        public LockerChamber Chamber { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnlockingGeneratorEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerUnlockingGeneratorEventArgs(Player player, Generator generator, bool canOpen) => (Player, Generator, CanOpen) = (player, generator, canOpen);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnlockingWarheadButtonEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerUnlockingWarheadButtonEventArgs(Player player, bool canOpen) => (Player, CanOpen) = (player, canOpen);
        public Player Player { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerEscapingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerEscapingEventArgs(Player player, RoleTypeId oldRole, RoleTypeId newRole, Escape.EscapeScenarioType scenario)
        {
            (Player, OldRole) = (player, oldRole);
            (NewRole, EscapeScenario) = (newRole, scenario);
        }

        public Player Player { get; }
        public RoleTypeId OldRole { get; }
        public RoleTypeId NewRole { get; set; }
        public Escape.EscapeScenarioType EscapeScenario { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerEscapedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerEscapedEventArgs(Player player, RoleTypeId oldRole, RoleTypeId newRole, Escape.EscapeScenarioType scenario)
        {
            (Player, OldRole) = (player, oldRole);
            (NewRole, EscapeScenarioType) = (newRole, scenario);
        }

        public Player Player { get; }
        public RoleTypeId OldRole { get; }
        public RoleTypeId NewRole { get; }
        public Escape.EscapeScenarioType EscapeScenarioType { get; }
    }

    public class PlayerHurtEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerHurtEventArgs(Player? attacker, Player player, DamageHandlerBase handler) => (Attacker, Player, DamageHandler) = (attacker, player, handler);
        public Player Player { get; }
        public Player? Attacker { get; }
        public DamageHandlerBase DamageHandler { get; }
    }

    public class PlayerDyingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDyingEventArgs(Player? attacker, Player player, DamageHandlerBase handler) => (Attacker, Player, DamageHandler) = (attacker, player, handler);
        public Player Player { get; }
        public Player? Attacker { get; }
        public DamageHandlerBase DamageHandler { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerHurtingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerHurtingEventArgs(Player? attacker, Player player, DamageHandlerBase handler) => (Attacker, Player, DamageHandler) = (attacker, player, handler);
        public Player Player { get; }
        public Player? Attacker { get; }
        public DamageHandlerBase DamageHandler { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerEffectUpdatingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerEffectUpdatingEventArgs(Player player, StatusEffectBase effect, byte intensity, float duration)
        {
            (Player, Effect) = (player, effect);
            (Intensity, Duration) = (intensity, duration);
        }

        public Player Player { get; }
        public StatusEffectBase Effect { get; }
        /// <summary>0 ends the effect; such a change cannot become another one.</summary>
        public byte Intensity { get; set; }
        public float Duration { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerFlippingCoinEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerFlippingCoinEventArgs(Player player, CoinItem coin) => (Player, CoinItem) = (player, coin);
        public Player Player { get; }
        public CoinItem CoinItem { get; }
        public Item Item => CoinItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUsingItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerUsingItemEventArgs(Player player, UsableItem item) => (Player, UsableItem) = (player, item);
        public Player Player { get; }
        public UsableItem UsableItem { get; }
        public Item Item => UsableItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUsedItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUsedItemEventArgs(Player player, UsableItem item) => (Player, UsableItem) = (player, item);
        public Player Player { get; }
        public UsableItem UsableItem { get; }
        public Item Item => UsableItem;
    }

    /// <summary>Not for armor, ammo and candies.</summary>
    public class PlayerPickingUpItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpItemEventArgs(Player player, Pickup pickup) => (Player, Pickup) = (player, pickup);
        public Player Player { get; }
        public Pickup Pickup { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>An item is null for empty hands.</summary>
    public class PlayerChangingItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerChangingItemEventArgs(Player player, Item? oldItem, Item? newItem) => (Player, OldItem, NewItem) = (player, oldItem, newItem);
        public Player Player { get; }
        public Item? OldItem { get; }
        public Item? NewItem { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>An item is null for empty hands.</summary>
    public class PlayerChangedItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedItemEventArgs(Player player, Item? oldItem, Item? newItem) => (Player, OldItem, NewItem) = (player, oldItem, newItem);
        public Player Player { get; }
        public Item? OldItem { get; }
        public Item? NewItem { get; }
    }

    public class PlayerDeathEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDeathEventArgs(Player? attacker, Player player, DamageHandlerBase handler, RoleTypeId oldRole, Vector3 oldPosition)
        {
            (Attacker, Player, DamageHandler) = (attacker, player, handler);
            (OldRole, OldPosition) = (oldRole, oldPosition);
        }

        public Player Player { get; }
        public Player? Attacker { get; }
        public DamageHandlerBase DamageHandler { get; }
        public RoleTypeId OldRole { get; }
        public Vector3 OldPosition { get; }
    }
}

namespace LabApi.Events.Arguments.ServerEvents
{
    public class RoundEndedEventArgs : EventArgs
    {
        internal RoundEndedEventArgs(RoundSummary.LeadingTeam team) => LeadingTeam = team;
        public RoundSummary.LeadingTeam LeadingTeam { get; }
    }

    /// <summary>A refused projectile is gone, while the game leaves it lying there.</summary>
    public class ProjectileExplodingEventArgs : EventArgs, Interfaces.IPlayerEvent, Interfaces.ICancellableEvent
    {
        internal ProjectileExplodingEventArgs(Player? player, TimedGrenadeProjectile grenade) => (Player, TimedGrenade) = (player, grenade);
        public Player? Player { get; }
        public TimedGrenadeProjectile TimedGrenade { get; }
        public TimedGrenadeProjectile Grenade => TimedGrenade;
        public Vector3 Position => TimedGrenade.Position;
        public bool IsAllowed { get; set; } = true;
    }
}

namespace LabApi.Events.Arguments.Scp096Events
{
    public class Scp096AddingTargetEventArgs : EventArgs, Interfaces.IPlayerEvent, Interfaces.ICancellableEvent
    {
        internal Scp096AddingTargetEventArgs(Player player, Player target, bool wasLooking) => (Player, Target, WasLooking) = (player, target, wasLooking);
        public Player Player { get; }
        public Player Target { get; }
        /// <summary>Rather than for hurting SCP-096.</summary>
        public bool WasLooking { get; }
        public bool IsAllowed { get; set; } = true;
    }
}

namespace LabApi.Events.Arguments.WarheadEvents
{
    public class WarheadDetonatedEventArgs : EventArgs { internal WarheadDetonatedEventArgs() { } }
}
