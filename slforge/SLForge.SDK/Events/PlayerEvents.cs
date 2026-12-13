namespace SLForge.SDK.Events;

/// <summary>
/// Player lifecycle identity as copied IDs. <see cref="PlayerIncarnation"/> distinguishes
/// a reused connection ID from the same player: deferred work must re-check it through
/// <see cref="TryGetPlayer"/> instead of acting on the raw connection ID.
/// </summary>
public sealed record PlayerEvent(int ConnectionId, uint NetId, int PlayerId, ulong PlayerIncarnation)
{
    /// <summary>Resolves this player incarnation, requiring owner-command context.</summary>
    public bool TryGetPlayer(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player))
            return false;
        if (!player.TryReadIncarnation(out var incarnation) || incarnation != PlayerIncarnation)
        {
            player = default;
            return false;
        }
        return true;
    }

    public Player GetPlayer() => TryGetPlayer(out var player) ? player
        : throw new GameEntityUnavailableException(
            $"Player for connection {ConnectionId} is no longer the incarnation reported by this event");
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

    public void Cancel() => IsCancelled = true;
}

/// <summary>A player died through the damage pipeline (after-only; death committed).</summary>
public sealed class PlayerDiedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public int? AttackerConnectionId { get; }
    public DamageKind Kind { get; }
    public DamageTranslation Translation { get; }
    /// <summary>Final damage amount after BeforeDamage adjustments.</summary>
    public double Damage { get; }

    internal PlayerDiedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        int? attackerConnectionId, DamageKind kind, DamageTranslation translation, double damage)
    {
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        AttackerConnectionId = attackerConnectionId;
        Kind = kind;
        Translation = translation;
        Damage = damage;
    }

    public bool TryGetPlayer(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player)) return false;
        if (!player.TryReadIncarnation(out var incarnation) || incarnation != PlayerIncarnation)
        {
            player = default;
            return false;
        }
        return true;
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
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Amount = amount;
        HealthAfter = healthAfter;
    }

    public bool TryGetPlayer(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player)) return false;
        if (!player.TryReadIncarnation(out var incarnation) || incarnation != PlayerIncarnation)
        {
            player = default;
            return false;
        }
        return true;
    }
}

/// <summary>
/// An effect's intensity changed through Session effect entry points
/// (admin/plugin enable/set/clear). Internal SCP/item applications that bypass
/// those entry points are not yet hooked.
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
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        EffectName = effectName;
        Intensity = intensity;
        Enabled = enabled;
    }

    public bool TryGetPlayer(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player)) return false;
        if (!player.TryReadIncarnation(out var incarnation) || incarnation != PlayerIncarnation)
        {
            player = default;
            return false;
        }
        return true;
    }
}

public sealed class BeforeDamageEvent
{
    public const double MaxDamage = 1_000_000;
    /// <summary>Victim connection ID (not a durable handle).</summary>
    public int Victim { get; }
    /// <summary>Attacker connection ID, when the damage has one.</summary>
    public int? Attacker { get; }
    public double Damage { get; private set; }
    public bool IsCancelled { get; private set; }
    /// <summary>Damage handler kind of this attempt.</summary>
    public DamageKind Kind { get; }
    /// <summary>Death translation for Universal/Scp kinds; Unknown otherwise.</summary>
    public DamageTranslation Translation { get; }

    public BeforeDamageEvent(int victim, int? attacker, double damage, bool cancelled = false,
        DamageKind kind = DamageKind.Universal, DamageTranslation translation = DamageTranslation.Unknown)
    {
        Victim = victim;
        Attacker = attacker;
        Damage = damage;
        IsCancelled = cancelled;
        Kind = kind;
        Translation = translation;
    }

    public void SetDamage(double damage)
    {
        if (!double.IsFinite(damage) || damage < 0 || damage > MaxDamage)
            throw new ArgumentOutOfRangeException(nameof(damage));
        Damage = damage;
    }

    public void Cancel() => IsCancelled = true;
}
