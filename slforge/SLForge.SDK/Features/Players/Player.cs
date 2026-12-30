namespace SLForge.SDK.Features.Players;

/// <summary>
/// A handle-backed player facade, not a live Unity object. IDs are captured at resolution;
/// use <see cref="ReadIdentity"/> to revalidate them. Live reads and writes require the
/// host's owner-command context. The handle can expire on disconnect or world reset.
/// </summary>
public readonly struct Player(EntityHandle handle, int connectionId, uint netId, int playerId) : IEquatable<Player>
{
    public EntityHandle Handle { get; } = handle;
    public ClientWorld ClientWorld => new(Handle);
    public int ConnectionId { get; } = connectionId;
    public uint NetId { get; } = netId;
    public int PlayerId { get; } = playerId;

    /// <summary>Captured identity, not a fresh lookup or proof of authentication.</summary>
    public PlayerIdentity Identity => new(Handle, ConnectionId, NetId, PlayerId);

    /// <summary>Checks the player handle, not merely its connection ID or network object.</summary>
    public bool Exists => Players.TryGet(Handle, out _);

    /// <summary>Health access for this same player generation.</summary>
    public Stats Stats => new(Handle);

    /// <summary>Live health. The host can reject access or report an absent health component.</summary>
    public float Health { get => Stats.Health; set => SetHealth(value); }

    /// <summary>Uses the authoritative host health setter; not a damage or healing event.</summary>
    public void SetHealth(float value) => Stats.SetHealth(value);

    /// <summary>Snapshot of players, including the host and players not ready yet, excluding dummies.
    /// This does not imply authentication. Handles check generation on each operation.</summary>
    public static IReadOnlyList<Player> List => Players.List;

    /// <summary>Looks up a Remote Admin ID, not a transport connection ID.</summary>
    public static Player Get(int playerId) => Players.GetByPlayerId(playerId);
    public static bool TryGet(int playerId, out Player player) => Players.TryGetByPlayerId(playerId, out player);
    public static Player? Find(int playerId) => TryGet(playerId, out var player) ? player : null;

    /// <summary>Numeric Remote Admin ID, unique exact nickname or unique prefix. Missing and
    /// ambiguous names throw; use Find or TryGet for user input.</summary>
    public static Player Get(string query) => Find(query)
        ?? throw new GameEntityUnavailableException("No unique player matches that query");
    public static bool TryGet(string? query, out Player player)
    {
        if (!string.IsNullOrWhiteSpace(query)) return Players.TryFind(query, out player);
        player = default;
        return false;
    }

    public static Player? Find(string? query) => TryGet(query, out var player) ? player : null;

    /// <summary>The player who ran a command; false for the server console.</summary>
    public static bool TryGet(CommandSystem.ICommandSender sender, out Player player)
    {
        player = default;
        return sender is SLForge.SDK.Plugin.PluginCommandContext context && context.TryGetPlayer(out player);
    }

    /// <summary>The player who ran a command, or null for the server console.</summary>
    public static Player? Get(CommandSystem.ICommandSender sender) => TryGet(sender, out var player) ? player : null;

    public static Player Get(EntityHandle handle) => Players.Get(handle);
    public static Player GetByConnectionId(int connectionId) => Players.GetByConnectionId(connectionId);
    public static bool TryGet(EntityHandle handle, out Player player) => Players.TryGet(handle, out player);
    public static bool TryGetByConnectionId(int connectionId, out Player player) => Players.TryGetByConnectionId(connectionId, out player);

    /// <summary>Refreshes metadata only if the same generation still exists.</summary>
    public PlayerIdentity ReadIdentity() => Players.Get(Handle).Identity;

    public bool TryReadIdentity(out PlayerIdentity identity)
    {
        if (Players.TryGet(Handle, out var current))
        {
            identity = current.Identity;
            return true;
        }
        identity = default;
        return false;
    }

    /// <summary>
    /// Captures the ABI-2 identity and health in the current owner-command context.
    /// This is a limited value snapshot, not an atomic native batch or full player state.
    /// </summary>
    public PlayerSnapshot ReadSnapshot()
    {
        var current = Players.Get(Handle);
        return new PlayerSnapshot(current.Identity, current.Health);
    }

    /// <summary>False for missing player or health; context and native errors still throw.</summary>
    public bool TryReadSnapshot(out PlayerSnapshot snapshot)
    {
        if (Players.TryGet(Handle, out var current) && current.Stats.TryGetHealth(out var health))
        {
            snapshot = new PlayerSnapshot(current.Identity, health);
            return true;
        }
        snapshot = default;
        return false;
    }

    /// <summary>
    /// Resolves the associated network object with its own generation. Never converts
    /// a player handle into an object handle or trusts the cached NetId on a stale player.
    /// </summary>
    public GameObject GetGameObject()
    {
        var current = Players.Get(Handle);
        return GameObjects.Get(current.NetId);
    }

    public bool TryGetGameObject(out GameObject obj)
    {
        if (Players.TryGet(Handle, out var current))
            return GameObjects.TryGet(current.NetId, out obj);
        obj = default;
        return false;
    }

    /// <summary>Requires the negotiated player extension V1 and owner-command context.</summary>
    public string Nickname => SlForgeGame.ReadNickname(Handle);
    /// <summary>The account, such as <c>76561198000000000@steam</c>, or null until the player has
    /// authenticated. Only an online-mode server verifies it. It is personal data: do not show it to
    /// other players or send it elsewhere.</summary>
    public string? UserId => SlForgeGame.ReadUserId(Handle);
    public Role Role => new(Handle);
    public global::SLForge.SDK.Features.Effects.Effects Effects => new(this);
    /// <summary>Shows a broadcast banner to this player only. See <see cref="Broadcasts"/>.</summary>
    public bool TrySendBroadcast(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal) =>
        SlForgeGame.TargetBroadcast(Handle, text, seconds, flags);

    public void Broadcast(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal) =>
        SendBroadcast(text, seconds, flags);

    public void SendBroadcast(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal)
    {
        if (!TrySendBroadcast(text, seconds, flags))
            throw new GameEntityUnavailableException($"Broadcast could not be sent to player {PlayerId}");
    }

    public bool TryGetRoom(out Room room) => SlForgeGame.TryCurrentRoom(Handle, out room);
    /// <summary>
    /// Applies universal damage through the real damage pipeline (god mode,
    /// protections, effect modifiers and death handling all apply). This is the
    /// RP/damage-system entry point: armor/ballistics rules belong in your
    /// BeforeDamage handlers or damage calculation before calling this.
    /// Returns false only when this player generation or its health is gone;
    /// <paramref name="died"/> reports whether the damage killed.
    /// </summary>
    public bool TryDamage(float amount, out bool died,
        DamageTranslation translation = DamageTranslation.Unknown, Player? attacker = null) =>
        SlForgeGame.Damage(Handle, attacker?.Handle ?? default, amount, (int)translation, out died);

    /// <summary>Applies universal damage; returns whether the player died. Throws when stale.</summary>
    public bool Damage(float amount, DamageTranslation translation = DamageTranslation.Unknown,
        Player? attacker = null)
    {
        if (!TryDamage(amount, out var died, translation, attacker))
            throw new GameEntityUnavailableException($"Player {PlayerId} is unavailable or has no health");
        return died;
    }

    public bool TrySetRole(RoleTypeId role, RoleSpawnFlags flags = RoleSpawnFlags.All) => Role.TrySet(role, flags);
    /// <summary>Sets or clears exactly one defined admin flag bit.</summary>
    public bool TrySetAdminFlag(AdminFlag flag, bool on) => SlForgeGame.PlayerSetAdminFlag(Handle, flag, on);
    public bool IsGodModeEnabled => TryGetAdminFlags(out var flags)
        ? (flags & AdminFlag.GodMode) != 0
        : throw new GameEntityUnavailableException("Player is no longer available");

    public bool TryGetAdminFlags(out AdminFlag flags) => SlForgeGame.TryPlayerAdminFlags(Handle, out flags);
    public bool TryGetMuteFlags(out VoiceMuteFlags flags) => SlForgeGame.TryPlayerMuteFlags(Handle, out flags);
    public bool TrySetMuteFlags(VoiceMuteFlags flags) => SlForgeGame.PlayerSetMuteFlags(Handle, flags);
    /// <summary>Administratively handcuffs this player (HOST-custody admin disarm semantics).</summary>
    public bool TryDisarm() => SlForgeGame.PlayerDisarm(Handle);
    /// <summary>Administratively releases this player's handcuffs.</summary>
    public bool TryRelease() => SlForgeGame.PlayerRelease(Handle);
    public void Heal(float amount, float maxHealthFraction = 1)
    {
        if (!TryHeal(amount, maxHealthFraction))
            throw new GameEntityUnavailableException("Player cannot be healed");
    }

    public bool TryHeal(float amount, float maxHealthFraction = 1) => Stats.TryHeal(amount, maxHealthFraction);
    public bool TryKill() => Stats.TryKill();
    /// <summary>Kills the player; the death screen and the body show <paramref name="reason"/>.
    /// False when the player is not alive or takes no damage (god mode, ghost).</summary>
    public bool TryKill(string reason) => SlForgeGame.PlayerKill(Handle, reason);
    /// <summary>A frag grenade goes off where the player stands and hurts everyone near it.</summary>
    public bool TryExplode() => SlForgeGame.PlayerExplode(Handle);
    /// <summary>The others see the player as <paramref name="role"/>; the player keeps the real
    /// role. Ends with <see cref="TryResetFakeRole"/> or the next role change.</summary>
    public bool TrySetFakeRole(RoleTypeId role) =>
        role != RoleTypeId.None && SlForgeGame.PlayerSetFakeRole(Handle, role);
    public bool TryResetFakeRole() => SlForgeGame.PlayerSetFakeRole(Handle, RoleTypeId.None);
    /// <summary>Only <paramref name="viewer"/> sees the player as <paramref name="role"/>, whatever
    /// <see cref="TrySetFakeRole"/> tells the others. Ends with <see cref="TryResetFakeRoleFor"/> or the
    /// player's next role change. Setting the same again sends nothing.</summary>
    /// <param name="viewer">A player, not a dummy.</param>
    /// <param name="role">The role.</param>
    /// <param name="unit">For Foundation forces, the number of the unit. Null keeps the player's own.</param>
    public bool TrySetFakeRoleFor(Player viewer, RoleTypeId role, byte? unit = null) =>
        role != RoleTypeId.None && SlForgeGame.PlayerSetSeenRole(Handle, viewer.Handle, role, unit ?? -1);
    public bool TryResetFakeRoleFor(Player viewer) =>
        SlForgeGame.PlayerSetSeenRole(Handle, viewer.Handle, RoleTypeId.None, -1);
    /// <summary>A ghost is invisible to the others and to spectators, is not heard nearby, takes
    /// no damage and does not set off Tesla gates. Ends with the next role change.</summary>
    public bool TrySetGhost(bool on) => SlForgeGame.PlayerSetGhost(Handle, on);
    public bool IsGhost => SlForgeGame.TryPlayerGhost(Handle, out var ghost) && ghost;
    /// <summary>A line in the player's own console, in a color such as "green" or "yellow".</summary>
    public bool TrySendConsoleMessage(string text, string color = "green") =>
        SlForgeGame.PlayerConsole(Handle, text, color);
    /// <summary>How the player's connection does, what they may do in Remote Admin, and how tall their role is.</summary>
    public bool TryGetFacts(out PlayerFacts facts)
    {
        bool ok = SlForgeGame.TryPlayerFacts(Handle, out int rtt, out int idle, out ulong permissions, out float height);
        facts = new PlayerFacts(TimeSpan.FromMilliseconds(rtt), TimeSpan.FromMilliseconds(idle), permissions, height);
        return ok;
    }
    /// <summary>The address the player has connected from. Personal data: keep it out of logs.</summary>
    public bool TryGetAddress(out string address) => SlForgeGame.TryPlayerAddress(Handle, out address);
    /// <summary>The player's rank with the most weight, null when it gives neither a badge nor the Remote Admin.</summary>
    public string? GroupName => SlForgeGame.TryPlayerGroup(Handle, out var group) && group.Length > 0 ? group : null;
    /// <summary>True when the player has a permission such as "myplugin.heal", of their own or by a rank. To change it
    /// see <see cref="SLForge.SDK.Plugin.Permissions"/>.</summary>
    public bool HasPermission(string permission) =>
        SlForgeGame.PermissionCheck(SLForge.SDK.Plugin.PermissionRequest.OfPlayer, Handle, permission);
    /// <summary>Everything the player is given. One like "myplugin.*" is told as written, even when something below it
    /// is refused, so ask <see cref="HasPermission"/> about a single permission.</summary>
    public IReadOnlyList<string> GetPermissions() =>
        SLForge.SDK.Plugin.PermissionRequest.Ask<string[]>(new { op = "given" }, Handle) ?? [];
    /// <summary>The player this one watches as a spectator.</summary>
    public bool TryGetSpectated(out Player target)
    {
        target = default;
        return TryGetSpectatedNetId(out var netId) && Players.TryGetByNetId(netId, out target);
    }
    /// <summary>As <see cref="TryGetSpectated"/>, without looking the target up.</summary>
    public bool TryGetSpectatedNetId(out uint netId) =>
        SlForgeGame.TryPlayerSpectated(Handle, out netId) && netId != 0;
    /// <summary>Puts a text on this player's screen until it is hidden. Players see it only with
    /// "Custom DisplayKit Elements" turned on in the game's interface settings.</summary>
    public bool TryShowText(string text, ScreenPlace place, out ScreenText shown)
    {
        bool ok = SlForgeGame.PlayerShowText(Handle, text, place.ToWire(), out int id);
        shown = ok ? new ScreenText(Handle, id) : default;
        return ok;
    }
    /// <summary>Starts a screen of boxes and texts for this player, who sees it after
    /// <see cref="Screen.TryShow"/>, with the same setting as for <see cref="TryShowText"/>.</summary>
    /// <param name="screen">The screen.</param>
    /// <param name="sortOrder">Screens with a higher number are in front.</param>
    public bool TryOpenScreen(out Screen screen, int? sortOrder = null)
    {
        bool ok = SlForgeGame.ScreenOpen(Handle, sortOrder, out int id);
        screen = ok ? new Screen(Handle, id) : default;
        return ok;
    }
    /// <summary>The game's own hint, in the lower middle of the screen. The next hint replaces it.</summary>
    public bool TrySendHint(string text, float seconds = 3) => SlForgeGame.PlayerHint(Handle, text, seconds);
    /// <summary>
    /// Shows the mark of a hit in the middle of the screen, with its sound. Whoever spectates the
    /// player gets it too. A usual hit has the size 1; less than 0 or more than 2.55 is cut off.
    /// </summary>
    public bool TryShowHitmarker(float size = 1, HitmarkerType type = HitmarkerType.Regular, bool playSound = true)
    {
        if (type is < HitmarkerType.None or > HitmarkerType.Blocked) throw new ArgumentOutOfRangeException(nameof(type));
        return SlForgeGame.ShowHitmarker(Handle, size, playSound, (int)type);
    }
    public Inventory Inventory => new(this);

    /// <summary>Reads state and inventory during this owner command; false for an unavailable or inconsistent player.</summary>
    public bool TryReadLoadout([System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out PlayerLoadout? loadout)
    {
        loadout = PlayerLoadout.Capture(this);
        return loadout is not null;
    }

    /// <summary>Shortcut for <c>Inventory.Items</c>.</summary>
    public IReadOnlyList<Item> Items => Inventory.Items;

    /// <summary>Shortcut for <c>Inventory.CurrentItem</c>; null when nothing is held.</summary>
    public Item? CurrentItem => Inventory.CurrentItem;

    public bool TryGetCurrentFirearm(out Firearm firearm, out FirearmSnapshot state) =>
        Inventory.TryGetCurrentFirearm(out firearm, out state);

    /// <summary>Shortcut for <c>Effects.TryEnable(effect)</c>.</summary>
    public bool TryEnableEffect(EffectType effect, float duration = 0) => Effects.TryEnable(effect, duration);

    /// <summary>Shortcut for <c>Effects.TryDisable(effect)</c>.</summary>
    public bool TryDisableEffect(EffectType effect) => Effects.TryDisable(effect);

    /// <summary>True when the effect is present with non-zero intensity.</summary>
    public bool HasEffect(EffectType effect) =>
        Effects.TryGetIntensity(effect, out var intensity) && intensity != 0;
    public Movement Movement => new(Handle);
    public bool IsAlive => Role.IsAlive;
    public float MaxHealth => Stats.MaxHealth;
    public void SetMaxHealth(float value) => Stats.SetMaxHealth(value);
    public void Teleport(System.Numerics.Vector3 position) => Movement.Teleport(position);
    public PlayerStateSnapshot ReadState() => PlayerStateSnapshot.From(ReadIdentity(), SlForgeGame.ReadPlayerState(Handle));

    public bool TryReadState(out PlayerStateSnapshot state)
    {
        if (TryReadIdentity(out var identity) && SlForgeGame.TryReadPlayerState(Handle, out var raw))
        {
            state = PlayerStateSnapshot.From(identity, raw);
            return true;
        }
        state = default;
        return false;
    }

    /// <summary>Monotonic incarnation of this connection. Changes when the connection ID is reused by a new player.</summary>
    public ulong Incarnation => SlForgeGame.ReadPlayerState(Handle).Incarnation;

    public bool TryReadIncarnation(out ulong incarnation)
    {
        bool ok = SlForgeGame.TryReadPlayerState(Handle, out var raw);
        incarnation = ok ? raw.Incarnation : 0;
        return ok;
    }

    /// <summary>Stored role pose position (alias for <c>Movement.StoredPosition</c>); not a live camera pose.</summary>
    public System.Numerics.Vector3 Position => Movement.StoredPosition;

    /// <summary>Stored role yaw in degrees (alias for <c>Movement.StoredYaw</c>).</summary>
    public float Yaw => Movement.StoredYaw;

    /// <summary>Teleports this player to another player's stored position. Yaw is not transferred (the host teleport path has no yaw).</summary>
    public bool TryTeleportTo(Player target)
    {
        if (!target.Movement.TryReadPose(out var position, out _))
            return false;
        return Movement.TryTeleport(position);
    }

    public void TeleportTo(Player target)
    {
        if (!TryTeleportTo(target))
            throw new GameEntityUnavailableException("Target pose or this player's teleport path is unavailable");
    }

    public RoleTypeId RoleType => Role.Type;
    public TeamId Team => Role.Team;
    public bool IsScp => Role.IsScp;

    /// <summary>The room the stored role pose is currently in, if the host can resolve one.</summary>
    public Room? CurrentRoom => TryGetRoom(out var room) ? room : null;

    public bool TryGetNickname(out string? nickname)
    {
        try { nickname = Nickname; return true; }
        catch (GameEntityUnavailableException) { nickname = null; return false; }
    }

    // Equality is identity, not a comparison of potentially stale captured metadata.
    public bool Equals(Player other) => Handle.Equals(other.Handle);
    public override bool Equals(object? obj) => obj is Player other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(Player left, Player right) => left.Equals(right);
    public static bool operator !=(Player left, Player right) => !left.Equals(right);
    public override string ToString() => $"Player {PlayerId} ({Handle})";
}
