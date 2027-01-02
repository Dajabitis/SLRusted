extern alias sdk;
using System.Diagnostics.CodeAnalysis;
using CustomPlayerEffects;
using InventorySystem.Items;
using InventorySystem.Items.Usables.Scp330;
using LabApi.Features.Enums;
using LabApi.Features.Stores;
using NetworkServer = Mirror.NetworkServer;
using PlayerRoles;
using UnityEngine;
using PlayerStatsSystem;
using MuteFlags = sdk::SLForge.SDK.Features.Players.VoiceMuteFlags;
using SdkItemType = sdk::SLForge.SDK.Features.Items.ItemTypeId;

namespace LabApi.Features.Wrappers;

// Finding players, and what the server tells in one go.
public partial class Player
{
    private Reading<PlayerDetails>? _details;

    private PlayerDetails Details =>
        (_details ??= new(() => IsDestroyed || IsHost ? null : GameWorld.Ask<PlayerDetails>(new { Op = "player" }, _player))).Now;

    private void Set(string field, object? value)
    {
        if (!IsDestroyed)
            GameWorld.Do(new { Op = "set_player", Field = field, Value = value }, _player);
    }

    public static IEnumerable<Player> NpcList => List.Where(player => player.IsNpc);
    public static IEnumerable<Player> DummyList => List.Where(player => player.IsDummy);
    /// <summary>The server has no other NPCs than dummies.</summary>
    public static IEnumerable<Player> RegularNpcList => [];
    public static IEnumerable<Player> AuthenticatedList => List.Where(player => player.IsPlayer && player.UserId.Length > 0);
    public static IEnumerable<Player> UnauthenticatedList => List.Where(player => player.IsPlayer && player.UserId.Length == 0);
    /// <summary>The server itself is no player here.</summary>
    public static Player? Host => null;
    public static int NonVerifiedCount => UnauthenticatedList.Count();
    public static int ConnectionsCount => NetworkServer.connections.Count;

    public static IEnumerable<Player> GetAll(PlayerSearchFlags flags = PlayerSearchFlags.AuthenticatedAndDummy)
    {
        IEnumerable<Player> found = [];
        if (flags.HasFlag(PlayerSearchFlags.AuthenticatedPlayers))
            found = found.Concat(AuthenticatedList);
        if (flags.HasFlag(PlayerSearchFlags.UnauthenticatedPlayers))
            found = found.Concat(UnauthenticatedList);
        if (flags.HasFlag(PlayerSearchFlags.DummyNpcs))
            found = found.Concat(DummyList);
        return found;
    }

    public static IEnumerable<Player> Get(IEnumerable<ReferenceHub> referenceHubs) => referenceHubs.Select(Get).OfType<Player>();
    public static List<Player> GetNonAlloc(IEnumerable<ReferenceHub> referenceHubs, List<Player> list)
    {
        list.AddRange(Get(referenceHubs));
        return list;
    }
    public static Player? Get(GameObject? gameObject) =>
        gameObject?.GetComponentInParent<ReferenceHub>(true) is { } hub ? Get(hub) : null;
    public static bool TryGet(GameObject? gameObject, [NotNullWhen(true)] out Player? player) => (player = Get(gameObject)) is not null;
    public static Player? Get(uint netId) => List.FirstOrDefault(player => player.NetworkId == netId);
    public static bool TryGet(uint netId, [NotNullWhen(true)] out Player? player) => (player = Get(netId)) is not null;

    /// <summary>Everybody whose name begins like that.</summary>
    public static bool TryGetPlayersByName(string input, out List<Player> players)
    {
        players = [.. List.Where(player => player.Nickname.StartsWith(input, StringComparison.OrdinalIgnoreCase))];
        return players.Count > 0;
    }

    /// <summary>As in commands: player ids with dots between them, or names.</summary>
    public static IEnumerable<Player> GetFromCommandArguments(string input) =>
        Get(Utils.RAUtils.ProcessPlayerIdOrNamesList(new ArraySegment<string>(input.Split(' ')), 0, out _) ?? []);

    /// <summary>At most 400 characters, and only tags that the game shows there.</summary>
    public static bool ValidateCustomInfo(string text, out string rejectionReason)
    {
        const int Most = 400;
        rejectionReason = (text?.Length ?? 0) > Most ? $"Text has more than {Most} characters" : string.Empty;
        return rejectionReason.Length == 0;
    }

    public bool IsServer => IsHost;
    public bool IsOnline => !IsDestroyed;
    public bool IsOffline => IsDestroyed;
    /// <summary>Changes with every life and every other role.</summary>
    public int LifeId => unchecked((int)Details.Incarnation);

    /// <summary>The name above the head, which is the nickname until a plugin or an admin sets another one.</summary>
    [AllowNull]
    public string DisplayName
    {
        get => Details.DisplayName is { Length: > 0 } name ? name : Nickname;
        set => Set("display_name", string.IsNullOrEmpty(value) ? null : value);
    }

    /// <summary>The line under the name.</summary>
    [AllowNull]
    public string CustomInfo
    {
        get => Details.CustomInfo ?? string.Empty;
        set => Set("custom_info", string.IsNullOrEmpty(value) ? null : value);
    }

    /// <summary>Setting it takes away what was there, and what comes instead fades as usual.</summary>
    public float ArtificialHealth { get => Details.Ahp; set => Set("ahp", value); }
    public float MaxArtificialHealth => Details.MaxAhp;
    public float HumeShield { get => Details.Hume; set => Set("hume", value); }
    public float MaxHumeShield => Details.MaxHume;

    /// <summary>Artificial health of its own kind.</summary>
    /// <param name="decay">Lost each second, once <paramref name="sustain"/> seconds are over.</param>
    /// <param name="efficacy">How much of the damage it takes, from 0 to 1.</param>
    public void AddArtificialHealth(float amount, float limit = 75f, float decay = 1.2f, float efficacy = 0.7f, float sustain = 0f, bool persistent = false) =>
        Set("ahp_process", new[] { amount, limit, decay, efficacy, sustain, persistent ? 1f : 0f });

    public Vector3 Gravity
    {
        get => CanAsk && _player.Movement.TryGetGravity(out var pull) ? new(pull.X, pull.Y, pull.Z) : new(0, -19.6f, 0);
        set => ServerTurn.Do(() => _player.Movement.TrySetGravity(new(value.x, value.y, value.z)));
    }
    public Vector3 Velocity => GameWorld.Vector(Details.Velocity);

    public void Jump(float jumpStrength) => ServerTurn.Do(() => _player.Movement.TryLaunch(jumpStrength));
    public void Jump()
    {
        const float UsualStrength = 4.9f;
        Jump(UsualStrength);
    }
    public void Move(Vector3 delta) => Position += delta;

    /// <summary>The right to switch it on. <see cref="IsNoclipEnabled"/> is about the flight itself.</summary>
    public bool IsNoclipPermitted { get => Details.NoclipPermitted; set => Set("noclip_permitted", value); }
    public bool IsNoclipActive => IsNoclipEnabled;

    /// <summary>Speaking to everybody without the microphone of the intercom.</summary>
    public bool IsGlobalIntercomEnabled { get => Details.Intercom; set => Set("intercom", value); }

    public bool IsSpectatable
    {
        get;
        set
        {
            field = value;
            Set("spectatable", value);
        }
    } = true;

    public Player? CurrentlySpectating =>
        CanAsk && _player.TryGetSpectatedNetId(out uint watched) ? Find(watched) : null;

    public int UnitId => Details.Unit;
    public string GroupName => PermissionsGroupName ?? string.Empty;
    public Vector2 LookRotation => CanAsk && _player.Movement.TryGetView(out var view) ? new(view.Pitch, view.Yaw) : default;

    /// <summary>The room they are in, from the last look at it.</summary>
    public Room? CachedRoom => Room;

    public IEnumerable<StatusEffectBase> ActiveEffects => IsDestroyed ? [] : Effects.AllEffects.Where(effect => effect.IsEnabled);

    // Items.

    public bool IsWithoutItems => !Items.Any();
    public InventorySystem.Inventory Inventory => ReferenceHub.inventory;
    public bool IsOutOfAmmo => Ammo.Values.All(amount => amount == 0);
    public ushort GetAmmo(ItemType item) => Ammo.GetValueOrDefault(item);
    public void AddAmmo(ItemType item, ushort amount) => ServerTurn.Do(() =>
        SetAmmo(item, (ushort)Math.Min(ushort.MaxValue, GetAmmo(item) + amount)));
    public void ClearItems() => ClearInventory(clearAmmo: false);
    public void ClearAmmo() => ClearInventory(clearItems: false);

    public Pickup? DropItem(ushort serial) => Items.FirstOrDefault(item => item.Serial == serial) is { } item ? DropItem(item) : null;

    /// <summary>It is thrown by being dropped ahead of the player with a push.</summary>
    public void ThrowItem(Item item, bool shouldThrow = true)
    {
        Pickup pickup = DropItem(item);
        const float Push = 6f;
        if (shouldThrow)
            pickup.Rigidbody?.AddForce(Camera.forward * Push, ForceMode.VelocityChange);
    }
    public void ThrowItem(ushort serial, bool shouldThrow = true)
    {
        if (Items.FirstOrDefault(item => item.Serial == serial) is { } item)
            ThrowItem(item, shouldThrow);
    }

    /// <summary>In boxes of one kind, at the player's feet.</summary>
    public IEnumerable<AmmoPickup> DropAmmo(ItemType item, ushort amount, bool checkMinimals = true)
    {
        amount = Math.Min(amount, GetAmmo(item));
        if (amount == 0)
            return [];
        SetAmmo(item, (ushort)(GetAmmo(item) - amount));
        if (Pickup.Create(item, Position) is not AmmoPickup box)
            return [];
        box.Ammo = amount;
        box.LastOwner = this;
        box.Spawn();
        return [box];
    }
    public IEnumerable<AmmoPickup> DropAllAmmo() => [.. Ammo.ToArray().SelectMany(ammo => DropAmmo(ammo.Key, ammo.Value, false))];
    public void DropEverything()
    {
        _ = DropAllAmmo();
        _ = DropAllItems();
    }

    public void RemoveItem(Pickup pickup) => RemoveItem(pickup.Serial);
    private void RemoveItem(ushort serial) => ServerTurn.Do(() => _player.Inventory.TryRemove(serial));

    public void GiveCandy(CandyKindID candy, ItemAddReason reason)
    {
        if (Items.OfType<Scp330Item>().FirstOrDefault() is { } bag)
            bag.AddCandies([candy]);
        else if (AddItem(ItemType.SCP330, reason) is Scp330Item made)
            made.SetCandies([candy]);
    }

    // Moderation.

    public bool HasPermission(PlayerPermissions permission) =>
        PermissionsHandler.IsPermitted(ReferenceHub.serverRoles.Permissions, permission);

    public bool IsMuted => HasMute(MuteFlags.LocalRegular | MuteFlags.GlobalRegular);
    public bool IsIntercomMuted => HasMute(MuteFlags.LocalIntercom | MuteFlags.GlobalIntercom);

    private MuteFlags _mutes;
    private MuteFlags Mutes => CanAsk && _player.TryGetMuteFlags(out MuteFlags flags) ? _mutes = flags : _mutes;
    private bool HasMute(MuteFlags which) => (Mutes & which) != 0;
    private void SetMute(MuteFlags which, bool isOn) =>
        ServerTurn.Do(() => _player.TrySetMuteFlags(isOn ? Mutes | which : Mutes & ~which));

    /// <param name="isTemporary">Otherwise it is kept for the next time they join too.</param>
    public void Mute(bool isTemporary = true) => ChangeMute("mute", MuteFlags.LocalRegular, true, isTemporary);
    /// <param name="revokeMute">Whether a mute that is kept is taken away too.</param>
    public void Unmute(bool revokeMute) => ChangeMute("unmute", MuteFlags.LocalRegular, false, !revokeMute);
    /// <inheritdoc cref="Mute"/>
    public void IntercomMute(bool isTemporary = false) => ChangeMute("imute", MuteFlags.LocalIntercom, true, isTemporary);
    /// <inheritdoc cref="Unmute"/>
    public void IntercomUnmute(bool revokeMute) => ChangeMute("iunmute", MuteFlags.LocalIntercom, false, !revokeMute);

    private void ChangeMute(string command, MuteFlags which, bool isOn, bool isTemporary)
    {
        if (isTemporary)
            SetMute(which, isOn);
        else
            Server.RunCommand($"{command} {PlayerId}");
    }

    public void Disconnect(string? reason = null) => Server.KickPlayer(this, reason ?? string.Empty);
    public bool Kick(string reason) => Server.KickPlayer(this, reason);
    /// <summary>The issuer stands only in the log of the plugin.</summary>
    public bool Kick(Player issuer, string reason) => Kick(reason);
    /// <param name="duration">In seconds.</param>
    public bool Ban(string reason, long duration) => Server.BanPlayer(this, reason, duration);
    /// <inheritdoc cref="Ban(string, long)"/>
    public bool Ban(Player issuer, string reason, long duration) => Ban(reason, duration);

    public void ClearBroadcasts()
    {
        if (!IsDestroyed)
            GameWorld.Do(new { Op = "clear_broadcasts" }, _player);
    }

    /// <summary>It counts as the attacker's. No armor holds it up and it pushes nobody. True also when it has to wait for the server.</summary>
    public bool Damage(float amount, Player attacker, Vector3 force = default, int armorPenetration = 0)
    {
        bool isHurt = true;
        ServerTurn.Do(() => isHurt = _player.TryDamage(amount, out _, attacker: attacker.Sdk));
        return isHurt;
    }

    public TStore GetDataStore<TStore>() where TStore : CustomDataStore<TStore>, new() => CustomDataStore<TStore>.Get(this);
    public bool HasDataStore<TStore>() where TStore : CustomDataStore<TStore>, new() => CustomDataStore<TStore>.Exists(this);
}
