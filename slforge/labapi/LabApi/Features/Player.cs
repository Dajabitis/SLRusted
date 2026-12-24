extern alias sdk;
using System.Diagnostics.CodeAnalysis;
using CommandSystem;
using PlayerRoles;
using RemoteAdmin;
using UnityEngine;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;
using SdkFlags = sdk::SLForge.SDK.World.PlayerFlags;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;
using SdkPlayers = sdk::SLForge.SDK.Features.Players.Players;
using SdkSpawnFlags = sdk::SLForge.SDK.Features.Roles.RoleSpawnFlags;
using SdkRole = sdk::SLForge.SDK.Features.Roles.RoleTypeId;

namespace LabApi.Features.Wrappers;

/// <summary>
/// A player. The same object stands for the player until they leave, so plugins can keep it as a
/// key. Use it on the server thread: in events, commands and coroutines.
/// </summary>
public class Player
{
    /// <summary>By net id, which the game does not use again.</summary>
    private static readonly Dictionary<uint, Player> Known = [];

    /// <summary>Raised inside <see cref="SetRole"/>, as the game does: old role, reason and flags.</summary>
    internal static Action<Player, RoleTypeId, RoleChangeReason, RoleSpawnFlags>? RoleSet;

    private readonly SdkPlayer _player;
    private string _nickname = string.Empty;
    private string _userId = string.Empty;
    private RoleTypeId _role = RoleTypeId.None;

    /// <summary>Someone who dies is a spectator by the time plugins hear of it, and until this is
    /// null again looks as they did when hit.</summary>
    internal (RoleTypeId Role, Vector3 Position, Room? Room)? AsTheyWere;

    private SdkFlags Flags => !IsDestroyed && SdkDecisions.TryGetPlayerFlags(_player, out SdkFlags flags) ? flags : SdkFlags.DoNotTrack;

    private Player(SdkPlayer player)
    {
        _player = player;
        ReferenceHub = new ReferenceHub(player);
    }

    internal static Player Of(SdkPlayer player)
    {
        if (!Known.TryGetValue(player.NetId, out Player? known))
            Known.Add(player.NetId, known = new Player(player));
        return known;
    }

    internal static Player? Find(uint netId) => Known.GetValueOrDefault(netId);

    /// <summary>Ends the object of a player who left. What it knew stays readable.</summary>
    internal void Leave()
    {
        IsDestroyed = true;
        Known.Remove(_player.NetId);
    }

    internal static void ForgetAll() => Known.Clear();

    /// <summary>Remembers what plugins still ask about a player who has left.</summary>
    internal void Remember() => _ = (Nickname, UserId, Role);

    public static IReadOnlyCollection<Player> List => [.. SdkPlayers.List.Concat(SdkPlayers.Dummies).Select(Of)];
    public static IEnumerable<Player> ReadyList => List.Where(player => player.IsReady);
    public static int Count => ReadyList.Count();

    public static Player? Get(ReferenceHub? referenceHub) => referenceHub is null ? null : Find(referenceHub.netId);
    public static Player? Get(ICommandSender? sender) => sender is PlayerCommandSender player ? Get(player.ReferenceHub) : null;
    public static bool TryGet(ICommandSender? sender, [NotNullWhen(true)] out Player? player) => (player = Get(sender)) is not null;
    public static Player? Get(int playerId) => List.FirstOrDefault(player => player.PlayerId == playerId);
    public static bool TryGet(int playerId, [NotNullWhen(true)] out Player? player) => (player = Get(playerId)) is not null;
    public static Player? Get(string? userId) =>
        string.IsNullOrEmpty(userId) ? null : List.FirstOrDefault(player => player.UserId == userId);
    public static bool TryGet(string? userId, [NotNullWhen(true)] out Player? player) => (player = Get(userId)) is not null;

    public ReferenceHub ReferenceHub { get; }
    public int PlayerId => _player.PlayerId;
    public uint NetworkId => _player.NetId;
    public bool IsHost => _player.ConnectionId == 0;
    public bool IsDummy => _player.ConnectionId < 0;
    public bool IsNpc => IsDummy;
    public bool IsPlayer => !IsHost && !IsNpc;
    public bool IsDestroyed { get; private set; }
    /// <summary>Has joined the game, rather than still being on the way in.</summary>
    public bool IsReady { get; internal set; }

    public string Nickname
    {
        get
        {
            if (!IsDestroyed && _player.TryGetNickname(out string? name) && !string.IsNullOrEmpty(name))
                _nickname = name;
            // The server's own log names them this way too.
            return _nickname.Length > 0 ? _nickname : $"Player {PlayerId}";
        }
    }

    public string DisplayName => Nickname;
    public string LogName => IsHost ? "SERVER CONSOLE" : $"{Nickname} ({UserId})";

    public string UserId
    {
        get
        {
            if (!IsDestroyed && _player.Exists && _player.UserId is { } id)
                _userId = id;
            return _userId;
        }
    }

    public RoleTypeId Role
    {
        get
        {
            if (AsTheyWere is { } before)
                return before.Role;
            if (!IsDestroyed && _player.Role.TryRead(out var role))
                _role = (RoleTypeId)role.Type;
            return _role;
        }
        set => SetRole(value);
    }

    public Team Team => Role.GetTeam();
    public bool IsAlive => Role.IsAlive();
    public bool IsSCP => Team == Team.SCPs;
    public bool IsHuman => IsAlive && !IsSCP;
    public bool IsNTF => Team == Team.FoundationForces;
    public bool IsChaos => Team == Team.ChaosInsurgency;
    public bool IsTutorial => Role == RoleTypeId.Tutorial;
    public bool IsOverwatchEnabled => Role == RoleTypeId.Overwatch;

    public float Health
    {
        get => _player.Stats.TryGetHealth(out float health) ? health : 0;
        set => _player.Stats.TrySetHealth(value);
    }

    public float MaxHealth
    {
        get => _player.Stats.TryGetMaxHealth(out float health) ? health : 0;
        set => _player.Stats.TrySetMaxHealth(value);
    }

    public Vector3 Position
    {
        get => AsTheyWere?.Position
            ?? (_player.Movement.TryGetStoredPosition(out var at) ? new Vector3(at.X, at.Y, at.Z) : default);
        set => _player.Movement.TryTeleport(new(value.x, value.y, value.z));
    }

    public Room? Room => AsTheyWere is { } before ? before.Room : _player.TryGetRoom(out var room) ? Room.Of(room) : null;

    /// <summary>Asked servers not to keep data about them. Also true while that is not known.</summary>
    public bool DoNotTrack => Flags.HasFlag(SdkFlags.DoNotTrack);
    public bool RemoteAdminAccess => Flags.HasFlag(SdkFlags.RemoteAdmin);
    public bool IsDisarmed => Flags.HasFlag(SdkFlags.Disarmed);

    public IEnumerable<Item> Items =>
        IsDestroyed || !_player.Exists ? [] : [.. _player.Inventory.Snapshots.Select(entry => ItemOf(entry.ItemTypeId, (ushort)entry.Serial))];
    public Item? CurrentItem =>
        !IsDestroyed && _player.Exists && _player.CurrentItem is { } item ? ItemOf((int)item.Type, item.Serial) : null;
    private Item ItemOf(int type, ushort serial) =>
        new(InventorySystem.Items.ItemBase.Of(_player, (InventorySystem.Items.ItemType)type, serial));

    public bool HasEffect<T>() where T : CustomPlayerEffects.StatusEffectBase =>
        !IsDestroyed && _player.Effects.IsEnabled(typeof(T).Name);

    /// <summary>The spectators who watch this player.</summary>
    public IEnumerable<Player> CurrentSpectators =>
        [.. List.Where(other => other != this && other._player.TryGetSpectatedNetId(out uint watched) && watched == NetworkId)];

    public void SetRole(RoleTypeId newRole, RoleChangeReason reason = RoleChangeReason.RemoteAdmin, RoleSpawnFlags flags = RoleSpawnFlags.All)
    {
        RoleTypeId old = Role;
        if (_player.TrySetRole((SdkRole)newRole, (SdkSpawnFlags)flags))
            RoleSet?.Invoke(this, old, reason, flags);
    }

    public void SendBroadcast(string message, ushort duration, Broadcast.BroadcastFlags type = Broadcast.BroadcastFlags.Normal, bool shouldClearPrevious = false)
    {
        // The server refuses an empty text, which the game shows as nothing.
        if (!IsDestroyed && !string.IsNullOrWhiteSpace(message))
            _player.TrySendBroadcast(message, duration, (sdk::SLForge.SDK.World.BroadcastFlags)type);
    }

    public void SendConsoleMessage(string message, string color = "green")
    {
        if (!IsDestroyed && !string.IsNullOrWhiteSpace(message))
            _player.TrySendConsoleMessage(message, color);
    }

    public void Kill() => _player.TryKill();
    public bool Kill(string reason, string cassieAnnouncement = "") => _player.TryKill(reason);
    public void Heal(float amount) => _player.TryHeal(amount);

    public override string ToString() => $"[Player: {LogName}]";
}

public static class Round
{
    public static bool IsRoundStarted => sdk::SLForge.SDK.World.Round.State.IsStarted;
}

public static class Server
{
    public static ushort Port { get; internal set; }

    public static void SendBroadcast(string message, ushort duration, Broadcast.BroadcastFlags type = Broadcast.BroadcastFlags.Normal, bool shouldClearPrevious = false)
    {
        if (!string.IsNullOrWhiteSpace(message))
            sdk::SLForge.SDK.World.Broadcasts.TrySend(message, duration, (sdk::SLForge.SDK.World.BroadcastFlags)type);
    }
}
