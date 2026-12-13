namespace SLForge.SDK.Events;

/// <summary>
/// Incarnation-bearing player identity carried by events. Unlike a raw
/// connection ID it stays unambiguous across connection-ID reuse and
/// reconnect: resolve it with <see cref="TryResolve"/> (deferred work must
/// re-resolve here instead of acting on copied IDs). Zero NetId/PlayerId/
/// Incarnation fields mean "not captured" and are not checked; a captured
/// nonzero field that no longer matches fails resolution. Handle-based
/// identity for live players is <see cref="PlayerIdentity"/>.
/// </summary>
public readonly record struct PlayerIncarnationIdentity(int ConnectionId, uint NetId, int PlayerId, ulong Incarnation)
{
    /// <summary>Resolves the same player incarnation, requiring owner-command context.</summary>
    public bool TryResolve(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player))
            return false;
        if (NetId != 0 && player.NetId != NetId
            || PlayerId != 0 && player.PlayerId != PlayerId
            || Incarnation != 0 && (!player.TryReadIncarnation(out var incarnation) || incarnation != Incarnation))
        {
            player = default;
            return false;
        }
        return true;
    }

    /// <summary>Resolves the same player incarnation; throws when gone or reused.</summary>
    public Player Resolve() => TryResolve(out var player) ? player
        : throw new GameEntityUnavailableException(
            $"Player for connection {ConnectionId} is no longer the incarnation captured by this identity");

    /// <summary>Captures this live player's current incarnation-bearing identity.</summary>
    public static bool TryCapture(Player player, out PlayerIncarnationIdentity identity)
    {
        if (!player.TryReadIncarnation(out var incarnation))
        {
            identity = default;
            return false;
        }
        identity = new(player.ConnectionId, player.NetId, player.PlayerId, incarnation);
        return true;
    }
}

/// <summary>
/// Player lifecycle identity as copied IDs. <see cref="PlayerIncarnation"/> distinguishes
/// a reused connection ID from the same player: deferred work must re-check it through
/// <see cref="TryGetPlayer"/> instead of acting on the raw connection ID.
/// </summary>
public sealed record PlayerEvent(int ConnectionId, uint NetId, int PlayerId, ulong PlayerIncarnation)
{
    /// <summary>Connection ID (non-negative; 0 is the legitimate host connection in tests).</summary>
    public int ConnectionId { get; init; } = ConnectionId >= 0
        ? ConnectionId
        : throw new ArgumentOutOfRangeException(nameof(ConnectionId), "Connection ID must be non-negative");

    /// <summary>This incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity Identity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    /// <summary>Resolves this player incarnation, requiring owner-command context.</summary>
    public bool TryGetPlayer(out Player player) => Identity.TryResolve(out player);

    public Player GetPlayer() => Identity.Resolve();
}

/// <summary>
/// A role assignment about to commit, before any teardown of the old role.
/// Set <see cref="NewRole"/>/<see cref="SpawnFlags"/> to change the assignment
/// (re-validated by the host; unsupported replacements cancel) or call
/// <see cref="Cancel"/> to keep the current role. Fires for every assignment
/// path when handled — including round-start assignment.
/// </summary>
public sealed class BeforeRoleChangeEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    /// <summary>Incarnation before this assignment's touch: deferred rechecks against
    /// it will (correctly) fail after the change commits — resolve the player here
    /// or re-resolve from the completed event instead of storing this value.</summary>
    public ulong PlayerIncarnation { get; }
    public RoleTypeId PreviousRole { get; }
    public RoleTypeId NewRole { get; set; }
    public RoleSpawnFlags SpawnFlags { get; set; }
    public string ChangeReason { get; }
    public bool IsCancelled { get; private set; }

    internal BeforeRoleChangeEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        RoleTypeId previousRole, RoleTypeId newRole, RoleSpawnFlags spawnFlags, string changeReason,
        bool cancelled = false)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentNullException.ThrowIfNull(changeReason);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        PreviousRole = previousRole;
        NewRole = newRole;
        SpawnFlags = spawnFlags;
        ChangeReason = changeReason;
        IsCancelled = cancelled;
    }

    /// <summary>This incarnation as a resolvable identity value (pre-touch; resolve during dispatch).</summary>
    public PlayerIncarnationIdentity Identity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    /// <summary>Resolves the player as of this dispatch, requiring owner-command context.</summary>
    public bool TryGetPlayer(out Player player) => Identity.TryResolve(out player);

    /// <summary>Resolves the player as of this dispatch; throws when gone or reused.</summary>
    public Player GetPlayer() => Identity.Resolve();

    public void Cancel() => IsCancelled = true;

    internal void RestoreState(RoleTypeId newRole, RoleSpawnFlags spawnFlags, bool cancelled)
    {
        NewRole = newRole;
        SpawnFlags = spawnFlags;
        IsCancelled = cancelled;
    }
}

/// <summary>A player died through the damage pipeline (after-only; death committed).</summary>
public sealed class PlayerDiedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Attacker connection ID, when the damage had one. Not durable: prefer <see cref="AttackerIdentity"/>.</summary>
    public int? AttackerConnectionId { get; }
    /// <summary>Attacker incarnation captured at death, when an attacker exists.</summary>
    public PlayerIncarnationIdentity? AttackerIdentity { get; }
    public DamageKind Kind { get; }
    public DamageTranslation Translation { get; }
    /// <summary>Final damage amount after BeforeDamage adjustments (-1 is the instant-kill sentinel).</summary>
    public double Damage { get; }

    internal PlayerDiedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        int? attackerConnectionId, DamageKind kind, DamageTranslation translation, double damage,
        uint attackerNetId = 0, int attackerPlayerId = 0, ulong attackerIncarnation = 0)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        if (!double.IsFinite(damage))
            throw new ArgumentOutOfRangeException(nameof(damage), "Death damage must be finite");
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        AttackerConnectionId = attackerConnectionId;
        AttackerIdentity = attackerConnectionId is null ? null
            : new(attackerConnectionId.Value, attackerNetId, attackerPlayerId, attackerIncarnation);
        Kind = kind;
        Translation = translation;
        Damage = damage;
    }

    /// <summary>The victim incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity Identity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    public bool TryGetPlayer(out Player player) => Identity.TryResolve(out player);

    /// <summary>Resolves the attacker incarnation captured at death; false when none or reused.</summary>
    public bool TryGetAttacker(out Player attacker)
    {
        if (AttackerIdentity is { } identity) return identity.TryResolve(out attacker);
        attacker = default;
        return false;
    }
}

/// <summary>Health increased through the central add-health path.</summary>
public sealed class PlayerHealedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Actual health gained after clamping.</summary>
    public float Amount { get; }
    public float HealthAfter { get; }

    internal PlayerHealedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        float amount, float healthAfter)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        if (!float.IsFinite(amount) || amount < 0)
            throw new ArgumentOutOfRangeException(nameof(amount), "Heal amount must be finite and non-negative");
        if (!float.IsFinite(healthAfter) || healthAfter < 0)
            throw new ArgumentOutOfRangeException(nameof(healthAfter), "Health after must be finite and non-negative");
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Amount = amount;
        HealthAfter = healthAfter;
    }

    /// <summary>The healed incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity Identity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    public bool TryGetPlayer(out Player player) => Identity.TryResolve(out player);
}

/// <summary>
/// An effect's intensity changed through the central effects store
/// (admin/plugin entry points, SCP/item applications, expiry and role-change
/// resets). Hypothermia forced exposure follows the same contract.
/// </summary>
public sealed class EffectStateChangedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Exact server effect name.</summary>
    public string EffectName { get; }
    /// <summary>Known typed effect for the name, or null for server-only effects.</summary>
    public EffectType? Effect => EffectNames.TryExact(EffectName);
    public byte Intensity { get; }
    public bool Enabled { get; }

    internal EffectStateChangedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        string effectName, byte intensity, bool enabled)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentNullException.ThrowIfNull(effectName);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        EffectName = effectName;
        Intensity = intensity;
        Enabled = enabled;
    }

    /// <summary>The subject incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity Identity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    public bool TryGetPlayer(out Player player) => Identity.TryResolve(out player);
}

public sealed class BeforeDamageEvent
{
    public const double MaxDamage = 1_000_000;
    /// <summary>Victim connection ID (not a durable handle).</summary>
    public int Victim { get; }
    /// <summary>Attacker connection ID, when the damage has one. Not durable: prefer <see cref="AttackerIdentity"/>.</summary>
    public int? Attacker { get; }
    /// <summary>Attacker incarnation captured at dispatch, when the damage has an attacker.</summary>
    public PlayerIncarnationIdentity? AttackerIdentity { get; }
    public double Damage { get; private set; }
    public bool IsCancelled { get; private set; }
    /// <summary>Damage handler kind of this attempt.</summary>
    public DamageKind Kind { get; }
    /// <summary>Death translation for Universal/Scp kinds; Unknown otherwise.</summary>
    public DamageTranslation Translation { get; }

    public BeforeDamageEvent(int victim, int? attacker, double damage, bool cancelled = false,
        DamageKind kind = DamageKind.Universal, DamageTranslation translation = DamageTranslation.Unknown,
        uint attackerNetId = 0, int attackerPlayerId = 0, ulong attackerIncarnation = 0)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(victim);
        if (attacker is < 0)
            throw new ArgumentOutOfRangeException(nameof(attacker), "Attacker connection ID must be non-negative");
        ValidateDamage(damage);
        Victim = victim;
        Attacker = attacker;
        AttackerIdentity = attacker is null ? null
            : new(attacker.Value, attackerNetId, attackerPlayerId, attackerIncarnation);
        Damage = damage;
        IsCancelled = cancelled;
        Kind = kind;
        Translation = translation;
    }

    /// <summary>Resolves the attacker incarnation captured at dispatch; false when none or reused.</summary>
    public bool TryGetAttacker(out Player attacker)
    {
        if (AttackerIdentity is { } identity) return identity.TryResolve(out attacker);
        attacker = default;
        return false;
    }

    public void SetDamage(double damage)
    {
        ValidateDamage(damage);
        Damage = damage;
    }

    public void Cancel() => IsCancelled = true;

    internal void RestoreState(double damage, bool cancelled)
    {
        Damage = damage;
        IsCancelled = cancelled;
    }

    static void ValidateDamage(double damage)
    {
        if (!double.IsFinite(damage) || damage < 0 || damage > MaxDamage)
            throw new ArgumentOutOfRangeException(nameof(damage),
                $"Damage must be finite and within [0, {MaxDamage}]");
    }
}
