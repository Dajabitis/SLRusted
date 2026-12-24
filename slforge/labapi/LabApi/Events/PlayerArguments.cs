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

    /// <summary>A player uses something that may need a keycard.</summary>
    internal interface IAccessEvent : IPlayerEvent
    {
        bool CanOpen { get; }
        bool IsAllowed { get; }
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
        internal PlayerInteractingLockerEventArgs(Player player, LockerChamber chamber, bool canOpen) => (Player, Chamber, CanOpen) = (player, chamber, canOpen);
        public Player Player { get; }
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

    public class PlayerEscapingEventArgs : EventArgs, IPlayerEvent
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

    /// <summary>Comes when the player has died already, so there is no way to stop it.</summary>
    public class PlayerDyingEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDyingEventArgs(Player? attacker, Player player, DamageHandlerBase handler) => (Attacker, Player, DamageHandler) = (attacker, player, handler);
        public Player Player { get; }
        public Player? Attacker { get; }
        public DamageHandlerBase DamageHandler { get; }
        public bool IsAllowed => true;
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
}

namespace LabApi.Events.Arguments.WarheadEvents
{
    public class WarheadDetonatedEventArgs : EventArgs { internal WarheadDetonatedEventArgs() { } }
}
