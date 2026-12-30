extern alias sdk;
using System.Diagnostics.CodeAnalysis;
using CommandSystem;
using CustomPlayerEffects;
using InventorySystem.Items;
using MapGeneration;
using Mirror;
using PlayerRoles;
using RemoteAdmin;
using UnityEngine;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;
using SdkFlags = sdk::SLForge.SDK.World.PlayerFlags;
using AdminFlag = sdk::SLForge.SDK.Features.Players.AdminFlag;
using SdkItemType = sdk::SLForge.SDK.Features.Items.ItemTypeId;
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

    // What was known last, for when the server cannot be asked.
    private SdkFlags _flags = SdkFlags.DoNotTrack;
    private float _health, _maxHealth, _stamina;
    private Vector3 _position;
    private Room? _room;
    private Item[] _items = [];
    private Item? _currentItem;

    private bool CanAsk => !IsDestroyed && ServerTurn.IsOpen;

    private SdkFlags Flags =>
        CanAsk ? _flags = SdkDecisions.TryGetPlayerFlags(_player, out SdkFlags flags) ? flags : SdkFlags.DoNotTrack : _flags;

    internal SdkPlayer Sdk => _player;

    static Player()
    {
        ReferenceHub.Everyone = () => List.Select(player => player.ReferenceHub);
        ReferenceHub.RoleOf = hub => Get(hub)?.Role ?? RoleTypeId.None;
        PlayerRoleManager.Set = (hub, role, reason, flags) => Get(hub)?.SetRole(role, reason, flags);
    }

    private Player(SdkPlayer player)
    {
        _player = player;
        ReferenceHub = new ReferenceHub(player);
        ReferenceHub.Follow(new PlayerPlace(this));
        ReadConnection();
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

    /// <summary>Remembers what plugins may ask about while the server cannot be asked.</summary>
    internal void RememberAll()
    {
        Remember();
        _ = (Flags, Health, MaxHealth, StaminaRemaining);
        _ = (Position, Room, Items);
        (CurrentItem as FirearmItem)?.Base.Read();
    }

    /// <summary>The health at this very moment, told by the server.</summary>
    internal void KnowHealth(float health) => _health = health;

    public static IReadOnlyCollection<Player> List =>
        ServerTurn.IsOpen ? [.. SdkPlayers.List.Concat(SdkPlayers.Dummies).Select(Of)] : [.. Known.Values];
    public static IEnumerable<Player> ReadyList => List.Where(player => player.IsReady);

    /// <summary>Who is let in already and not counted by the server yet.</summary>
    internal static Func<int>? Entering;
    private static int _count;

    /// <summary>Who takes a slot. Unlike in LabAPI that is everybody from the moment they are let in, and no dummy.</summary>
    public static int Count =>
        ServerTurn.IsOpen ? _count = sdk::SLForge.SDK.World.Server.PlayerCount + (Entering?.Invoke() ?? 0) : _count;

    public static Player? Get(ReferenceHub? referenceHub) => referenceHub is null ? null : Find(referenceHub.netId);
    public static Player? Get(ICommandSender? sender) => sender is PlayerCommandSender player ? Get(player.ReferenceHub) : null;
    public static bool TryGet(ICommandSender? sender, [NotNullWhen(true)] out Player? player) => (player = Get(sender)) is not null;
    public static Player? Get(int playerId) => List.FirstOrDefault(player => player.PlayerId == playerId);
    public static bool TryGet(int playerId, [NotNullWhen(true)] out Player? player) => (player = Get(playerId)) is not null;
    public static Player? Get(string? userId) =>
        string.IsNullOrEmpty(userId) ? null : List.FirstOrDefault(player => player.UserId == userId);
    public static bool TryGet(string? userId, [NotNullWhen(true)] out Player? player) => (player = Get(userId)) is not null;

    public static Player? GetByDisplayName(string input, bool requireFullMatch = false) => GetByName(input, requireFullMatch, player => player.DisplayName);
    public static Player? GetByNickname(string input, bool requireFullMatch = false) => GetByName(input, requireFullMatch, player => player.Nickname);
    public static Player? GetByName(string input, bool requireFullMatch, Func<Player, string> propertySelector) =>
        List.OrderBy(propertySelector).FirstOrDefault(player => requireFullMatch
            ? propertySelector(player).Equals(input, StringComparison.OrdinalIgnoreCase)
            : propertySelector(player).StartsWith(input, StringComparison.OrdinalIgnoreCase));

    /// <summary>Brings the fields up to date that plugins read about the connection and permissions.</summary>
    internal void ReadConnection()
    {
        if (!CanAsk || !_player.TryGetFacts(out var facts))
            return;
        (ConnectionToClient.rtt, ConnectionToClient.lastMessageTime) = (facts.RoundTrip.TotalSeconds, Time.time - (float)facts.Silence.TotalSeconds);
        _ = PermissionsGroupName;
        (ReferenceHub.serverRoles.Permissions, ReferenceHub.serverRoles.RemoteAdmin) = (facts.Permissions, RemoteAdminAccess);
        if (ConnectionToClient.address.Length == 0 && _player.TryGetAddress(out string address))
            ConnectionToClient.address = address;
    }

    public ReferenceHub ReferenceHub { get; }
    /// <summary>Components that a plugin adds here stay until the player leaves.</summary>
    public GameObject GameObject => ReferenceHub.gameObject;
    public PlayerRoleBase RoleBase => ReferenceHub.roleManager.CurrentRole;
    /// <summary>Personal data: keep it out of logs.</summary>
    public string IpAddress => ConnectionToClient.address;
    public NetworkConnection Connection => ReferenceHub.connectionToClient;
    public NetworkConnectionToClient ConnectionToClient => ReferenceHub.connectionToClient;
    public int PlayerId => _player.PlayerId;
    public uint NetworkId => _player.NetId;
    public bool IsHost => _player.ConnectionId == 0;
    public bool IsDummy => _player.ConnectionId < 0;
    public bool IsNpc => IsDummy;
    public bool IsPlayer => !IsHost && !IsNpc;
    public bool IsDestroyed { get; private set; }
    /// <summary>Has joined the game, rather than still being on the way in.</summary>
    public bool IsReady { get; internal set; }

    private string? _group;

    internal bool IsGiven(string permission) => CanAsk && !string.IsNullOrWhiteSpace(permission) && _player.HasPermission(permission);
    internal IReadOnlyList<string> GivenPermissions => CanAsk ? _player.GetPermissions() : [];

    /// <summary>Unlike in LabAPI this is the group the player is in now, also one given with <c>setgroup</c>.</summary>
    public string? PermissionsGroupName => CanAsk ? _group = _player.GroupName : _group;

    public string Nickname
    {
        get
        {
            if (CanAsk && _player.TryGetNickname(out string? name) && !string.IsNullOrEmpty(name))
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
            if (CanAsk && _player.Exists && _player.UserId is { } id)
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
            if (CanAsk && _player.Role.TryRead(out var role))
                _role = (RoleTypeId)role.Type;
            return _role;
        }
        set => SetRole(value);
    }

    public Team Team => Role.GetTeam();
    public Faction Faction => Team.GetFaction();
    public bool IsAlive => Role.IsAlive();
    public bool IsSCP => Team == Team.SCPs;
    public bool IsHuman => IsAlive && !IsSCP;
    public bool IsNTF => Team == Team.FoundationForces;
    public bool IsChaos => Team == Team.ChaosInsurgency;
    public bool IsTutorial => Role == RoleTypeId.Tutorial;
    public bool IsOverwatchEnabled { get => ReferenceHub.serverRoles.IsInOverwatch; set => ReferenceHub.serverRoles.IsInOverwatch = value; }

    public float Health
    {
        get => CanAsk ? _health = _player.Stats.TryGetHealth(out float health) ? health : 0 : _health;
        set
        {
            _health = value;
            ServerTurn.Do(() => _player.Stats.TrySetHealth(value));
        }
    }

    public float MaxHealth
    {
        get => CanAsk ? _maxHealth = _player.Stats.TryGetMaxHealth(out float health) ? health : 0 : _maxHealth;
        set
        {
            _maxHealth = value;
            ServerTurn.Do(() => _player.Stats.TrySetMaxHealth(value));
        }
    }

    /// <summary>From 0 to 1; 0 for roles without stamina.</summary>
    public float StaminaRemaining
    {
        get => CanAsk ? _stamina = _player.Stats.TryGetStamina(out float stamina) ? stamina : 0 : _stamina;
        set
        {
            _stamina = value;
            ServerTurn.Do(() => _player.Stats.TrySetStamina(value));
        }
    }

    public Vector3 Position
    {
        get
        {
            if (AsTheyWere is { } before)
                return before.Position;
            if (CanAsk)
                _position = _player.Movement.TryGetStoredPosition(out var at) ? new Vector3(at.X, at.Y, at.Z) : default;
            return _position;
        }
        set
        {
            _position = value;
            ServerTurn.Do(() => _player.Movement.TryTeleport(new(value.x, value.y, value.z)));
        }
    }

    public Room? Room =>
        AsTheyWere is { } before ? before.Room
        : CanAsk ? _room = _player.TryGetRoom(out var room) ? Room.Of(room) : null
        : _room;

    public FacilityZone Zone => Room?.Zone ?? FacilityZone.None;

    /// <summary>Asked servers not to keep data about them. Also true while that is not known.</summary>
    public bool DoNotTrack => Flags.HasFlag(SdkFlags.DoNotTrack);
    public bool RemoteAdminAccess => Flags.HasFlag(SdkFlags.RemoteAdmin);
    public bool IsDisarmed
    {
        get => Flags.HasFlag(SdkFlags.Disarmed);
        set
        {
            _flags = value ? _flags | SdkFlags.Disarmed : _flags & ~SdkFlags.Disarmed;
            ServerTurn.Do(() => _ = value ? _player.TryDisarm() : _player.TryRelease());
        }
    }

    public bool IsGodModeEnabled { get => Has(AdminFlag.GodMode); set => Set(AdminFlag.GodMode, value); }
    public bool IsBypassEnabled { get => Has(AdminFlag.BypassMode); set => Set(AdminFlag.BypassMode, value); }
    public bool IsNoclipEnabled { get => Has(AdminFlag.NoClip); set => Set(AdminFlag.NoClip, value); }

    private bool Has(AdminFlag flag) => CanAsk && _player.TryGetAdminFlags(out AdminFlag flags) && flags.HasFlag(flag);
    private void Set(AdminFlag flag, bool isOn) => ServerTurn.Do(() => _player.TrySetAdminFlag(flag, isOn));

    /// <summary>Where they look from and to. It cannot be moved.</summary>
    public Transform Camera
    {
        get
        {
            if (field is null)
            {
                field = new GameObject("PlayerCamera").transform;
                field.Real = new CameraPlace(this);
            }
            return field;
        }
    }

    /// <summary>Which way the body faces.</summary>
    public Quaternion Rotation =>
        CanAsk && _player.Movement.TryGetStoredYaw(out float yaw) ? Quaternion.Euler(0, yaw, 0) : Quaternion.identity;

    public Vector3 Scale
    {
        get => CanAsk && _player.Movement.TryGetScale(out var scale) ? new Vector3(scale.X, scale.Y, scale.Z) : Vector3.one;
        set => ServerTurn.Do(() => _player.Movement.TrySetScale(new(value.x, value.y, value.z)));
    }

    public IEnumerable<Item> Items
    {
        get
        {
            if (IsDestroyed)
                return [];
            if (CanAsk)
                _items = _player.Exists ? [.. _player.Inventory.Snapshots.Select(entry => ItemOf(entry.ItemTypeId, (ushort)entry.Serial))] : [];
            return _items;
        }
    }

    public Item? CurrentItem
    {
        get
        {
            if (IsDestroyed)
                return null;
            if (CanAsk)
                _currentItem = _player.Exists && _player.CurrentItem is { } item ? ItemOf((int)item.Type, item.Serial) : null;
            return _currentItem;
        }
    }

    public bool IsInventoryFull => Items.Count() >= MaxItems;
    private const int MaxItems = 8;

    /// <summary>Null when there is no room, or when it has to wait for the server.</summary>
    public Item? AddItem(ItemType item, ItemAddReason reason = ItemAddReason.AdminCommand)
    {
        Item? added = null;
        ServerTurn.Do(() =>
        {
            if (_player.Inventory.TryGive((SdkItemType)item, out ushort serial) && serial != 0)
                added = ItemOf((int)item, serial);
        });
        return added;
    }

    public void RemoveItem(Item item) => RemoveItem(item.Base);
    public void RemoveItem(ItemBase item) => ServerTurn.Do(() => _player.Inventory.TryRemove(item.ItemSerial));
    public void RemoveItem(ItemType item, int maxAmount = 1) => ServerTurn.Do(() =>
    {
        while (maxAmount-- > 0 && _player.Inventory.TryRemoveFirst((SdkItemType)item)) { }
    });

    public Pickup DropItem(Item item) => DropItem(item.Base);
    public Pickup DropItem(ItemBase item)
    {
        ServerTurn.Do(() => _player.Inventory.TryDrop(item.ItemSerial));
        Pickup pickup = (ServerTurn.IsOpen ? Pickup.Get(item.ItemSerial) : null) ?? Pickup.Of(item.ItemTypeId, item.ItemSerial, 0, Position, 0);
        pickup.LastOwner = this;
        return pickup;
    }
    public IEnumerable<Pickup> DropAllItems() => [.. Items.ToArray().Select(DropItem)];

    public void ClearInventory(bool clearAmmo = true, bool clearItems = true) => ServerTurn.Do(() =>
    {
        if (clearAmmo)
            foreach (var ammo in _player.Inventory.Ammo)
                _player.Inventory.TrySetAmmo(ammo.Type, 0);
        if (clearItems)
            foreach (var item in _player.Inventory.Snapshots)
                _player.Inventory.TryRemove((ushort)item.Serial);
    });

    /// <summary>A copy; use <see cref="SetAmmo"/> to change it.</summary>
    public Dictionary<ItemType, ushort> Ammo =>
        CanAsk && _player.Exists ? _player.Inventory.Ammo.ToDictionary(ammo => (ItemType)ammo.ItemTypeId, ammo => (ushort)ammo.Amount) : [];
    public void SetAmmo(ItemType item, ushort amount) => ServerTurn.Do(() => _player.Inventory.TrySetAmmo((SdkItemType)item, amount));

    internal Item ItemOf(int type, ushort serial) =>
        Item.Of(InventorySystem.Items.ItemBase.Of(_player, (InventorySystem.Items.ItemType)type, serial));

    private PlayerEffectsController Effects => ReferenceHub.playerEffectsController;

    public bool HasEffect<T>() where T : StatusEffectBase => !IsDestroyed && TryGetEffect(out T? effect) && effect.IsEnabled;
    public T? GetEffect<T>() where T : StatusEffectBase => Effects.GetEffect<T>();
    public bool TryGetEffect<T>([NotNullWhen(true)] out T? effect) where T : StatusEffectBase =>
        Effects.TryGetEffect(out effect) && effect is not null;
    public bool TryGetEffect(string effectName, [NotNullWhen(true)] out StatusEffectBase? effect) =>
        Effects.TryGetEffect(effectName, out effect) && effect is not null;
    public void EnableEffect<T>(byte intensity = 1, float duration = 0f, bool addDuration = false) where T : StatusEffectBase =>
        EnableEffect(GetEffect<T>(), intensity, duration, addDuration);
    public void EnableEffect(StatusEffectBase? effect, byte intensity = 1, float duration = 0f, bool addDuration = false)
    {
        if (!IsDestroyed)
            effect?.ServerSetState(intensity, duration, addDuration);
    }
    public void DisableEffect<T>() where T : StatusEffectBase => DisableEffect(GetEffect<T>());
    public void DisableEffect(StatusEffectBase? effect)
    {
        if (!IsDestroyed)
            effect?.ServerDisable();
    }
    public void DisableAllEffects()
    {
        if (!IsDestroyed)
            Effects.DisableAllEffects();
    }

    /// <summary>The spectators who watch this player.</summary>
    public IEnumerable<Player> CurrentSpectators => !CanAsk ? [] :
        [.. List.Where(other => other != this && other._player.TryGetSpectatedNetId(out uint watched) && watched == NetworkId)];

    public void SetRole(RoleTypeId newRole, RoleChangeReason reason = RoleChangeReason.RemoteAdmin, RoleSpawnFlags flags = RoleSpawnFlags.All)
    {
        ServerTurn.Do(() =>
        {
            RoleTypeId old = Role;
            if (_player.TrySetRole((SdkRole)newRole, (SdkSpawnFlags)flags))
                RoleSet?.Invoke(this, old, reason, flags);
        });
    }

    public void SendBroadcast(string message, ushort duration, Broadcast.BroadcastFlags type = Broadcast.BroadcastFlags.Normal, bool shouldClearPrevious = false)
    {
        // The server refuses an empty text, which the game shows as nothing.
        if (!IsDestroyed && !string.IsNullOrWhiteSpace(message))
            ServerTurn.Do(() => _player.TrySendBroadcast(message, duration, (sdk::SLForge.SDK.World.BroadcastFlags)type));
    }

    /// <summary>A text in the lower middle of the screen. The next hint replaces it.</summary>
    public void SendHint(string text, float duration = 3f)
    {
        if (!IsDestroyed && IsPlayer)
            ServerTurn.Do(() => _player.TrySendHint(text ?? string.Empty, duration));
    }

    /// <summary>The mark of a hit, also for those who spectate the player.</summary>
    public void SendHitMarker(float size = 1f) => Hitmarker.SendHitmarkerDirectly(ReferenceHub, size);

    public void SendConsoleMessage(string message, string color = "green")
    {
        if (!IsDestroyed && !string.IsNullOrWhiteSpace(message))
            ServerTurn.Do(() => _player.TrySendConsoleMessage(message, color));
    }

    public void Kill() => ServerTurn.Do(() => _player.TryKill());
    /// <summary>True also when it has to wait for the server.</summary>
    public bool Kill(string reason, string cassieAnnouncement = "")
    {
        bool isKilled = true;
        ServerTurn.Do(() => isKilled = _player.TryKill(reason));
        return isKilled;
    }
    /// <summary>The reason is only shown when it kills. True also when it has to wait for the server.</summary>
    public bool Damage(float amount, string reason, string cassieAnnouncement = "")
    {
        bool isHurt = true;
        ServerTurn.Do(() => isHurt = amount >= Health
            ? _player.TryKill(reason)
            : _player.TryDamage(amount, out _));
        return isHurt;
    }
    public void Heal(float amount) => ServerTurn.Do(() => _player.TryHeal(amount));

    public override string ToString() => $"[Player: {LogName}]";
}

public static class Round
{
    private static sdk::SLForge.SDK.World.RoundSnapshot _state;

    // While the server cannot be asked, as of the last frame.
    internal static sdk::SLForge.SDK.World.RoundSnapshot State =>
        ServerTurn.IsOpen ? _state = sdk::SLForge.SDK.World.Round.State : _state;

    public static bool IsRoundStarted => State.IsStarted;
    public static bool IsRoundEnded => IsRoundStarted && State.IsSummaryActive;
    public static bool IsRoundInProgress => IsRoundStarted && !IsRoundEnded;
    public static TimeSpan Duration => TimeSpan.FromSeconds(State.ElapsedSeconds ?? 0);
}

public static class Server
{
    public static ushort Port { get; internal set; }

    /// <summary>As in <c>config_gameplay.txt</c>. Plugins cannot change it here.</summary>
    public static int MaxPlayers => sdk::SLForge.SDK.World.Server.MaxPlayers;

    /// <summary>Frames a second of the plugins, 60 at most. The server itself may do more.</summary>
    public static double Tps => Time.smoothDeltaTime > 0 ? Math.Round(1 / Time.smoothDeltaTime) : 0;

    /// <summary>As <see cref="ServerConsole.EnterCommand"/>.</summary>
    public static string RunCommand(string command, CommandSender? sender = null) => ServerConsole.EnterCommand(command, sender);

    public static void SendBroadcast(string message, ushort duration, Broadcast.BroadcastFlags type = Broadcast.BroadcastFlags.Normal, bool shouldClearPrevious = false)
    {
        if (!string.IsNullOrWhiteSpace(message))
            ServerTurn.Do(() => sdk::SLForge.SDK.World.Broadcasts.TrySend(message, duration, (sdk::SLForge.SDK.World.BroadcastFlags)type));
    }
}
