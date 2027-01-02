using CustomPlayerEffects;
using InventorySystem.Items;
using LabApi.Features.Wrappers;
using PlayerRoles;
using PlayerStatsSystem;
using UnityEngine;
using VoiceChat.Networking;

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
            NewRole = PlayerRoleBase.Of(newRole);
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
            (Player, Role) = (player, PlayerRoleBase.Of(role));
            (UseSpawnPoint, SpawnLocation) = (useSpawnPoint, player.Position);
        }

        public Player Player { get; }
        public PlayerRoleBase Role { get; }
        public bool UseSpawnPoint { get; }
        public Vector3 SpawnLocation { get; }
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

    /// <summary>Comes when the player joins, not before as in LabAPI.</summary>
    public class PlayerPreAuthenticatedEventArgs : EventArgs
    {
        internal PlayerPreAuthenticatedEventArgs(string userId, string ipAddress) => (UserId, IpAddress) = (userId, ipAddress);
        public string UserId { get; }
        /// <summary>Personal data: keep it out of logs.</summary>
        public string IpAddress { get; }
    }

    /// <summary>Asked ten times a second for each two players. Who is not visible looks like a spectator.</summary>
    public class PlayerValidatedVisibilityEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerValidatedVisibilityEventArgs(Player observer, Player target) => (Player, Target) = (observer, target);
        /// <summary>Who looks.</summary>
        public Player Player { get; }
        public Player Target { get; }
        public bool IsVisible { get; set; } = true;
    }

    /// <summary>Up to 50 a second for everybody who speaks, each with 20 milliseconds of Opus.</summary>
    public class PlayerSendingVoiceMessageEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        private VoiceMessage _message;
        internal PlayerSendingVoiceMessageEventArgs(Player player, VoiceMessage message) => (Player, _message) = (player, message);
        public Player Player { get; }
        /// <summary>Its channel and data may be changed, its speaker not.</summary>
        public ref VoiceMessage Message => ref _message;
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>For every listener, also those who would not hear it: their channel is <c>None</c>. Not for the speaker.</summary>
    public class PlayerReceivingVoiceMessageEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        private VoiceMessage _message;
        internal PlayerReceivingVoiceMessageEventArgs(Player player, VoiceMessage message) => (Player, _message) = (player, message);
        public Player Player { get; }
        public Player? Sender => Player.Get(_message.Speaker);
        public ref VoiceMessage Message => ref _message;
        public bool IsAllowed { get; set; } = true;
    }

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

    public class PlayerChangedSpectatorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedSpectatorEventArgs(Player player, Player? oldTarget, Player? newTarget) =>
            (Player, OldTarget, NewTarget) = (player, oldTarget, newTarget);
        public Player Player { get; }
        public Player? OldTarget { get; }
        public Player? NewTarget { get; }
    }

    /// <summary>With the next frame. The player is where they died until every handler has run.</summary>
    public class PlayerSpawnedRagdollEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSpawnedRagdollEventArgs(Player player, Ragdoll ragdoll) => (Player, Ragdoll) = (player, ragdoll);
        public Player Player { get; }
        public Ragdoll Ragdoll { get; }
        public PlayerStatsSystem.DamageHandlerBase DamageHandler => Ragdoll.DamageHandler;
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
}
