namespace SLForge.SDK.Features.Players;

/// <summary>Handle-backed view of the currently supported player statistics.</summary>
public readonly struct Stats : IEquatable<Stats>
{
    public EntityHandle Handle { get; }
    internal Stats(EntityHandle handle) => Handle = handle;

    /// <summary>Heals up to a fraction of max health without lowering existing health.</summary>
    public bool TryHeal(float amount, float maxHealthFraction = 1) => SlForgeGame.AddHealth(Handle, amount, maxHealthFraction);

    /// <summary>Heals; throws when the host rejects the operation.</summary>
    public void Heal(float amount, float maxHealthFraction = 1)
    {
        if (!TryHeal(amount, maxHealthFraction))
            throw new GameEntityUnavailableException("Player is unavailable or has no health stat");
    }

    /// <summary>Uses the authoritative admin kill damage path, not SetHealth(0).</summary>
    public bool TryKill() => SlForgeGame.Kill(Handle);

    /// <summary>Kills the player; throws when the host rejects the operation.</summary>
    public void Kill()
    {
        if (!TryKill())
            throw new GameEntityUnavailableException("Player is unavailable");
    }

    public bool TryReadCombat(out CombatStatsSnapshot state) => SlForgeGame.TryCombatStats(Handle, out state);

    /// <summary>Captures health, shields and artificial health in one host read.</summary>
    public CombatStatsSnapshot ReadCombat() => TryReadCombat(out var state) ? state
        : throw new GameEntityUnavailableException("Player has no combat health state");

    public float HumeShield => ReadCombat().HumeShield;
    public float ArtificialHealth => ReadCombat().ArtificialHealth;

    public float Health => SlForgeGame.GetPlayerHealth(Handle);
    /// <summary>From 0 to 1. False for roles without stamina.</summary>
    public bool TryGetStamina(out float stamina) => SlForgeGame.TryPlayerStamina(Handle, out stamina);
    public bool TrySetStamina(float stamina) => SlForgeGame.PlayerSetStamina(Handle, stamina);

    public bool TryGetHealth(out float health) => SlForgeGame.TryGetPlayerHealth(Handle, out health);

    public float MaxHealth
    {
        get
        {
            var state = SlForgeGame.ReadPlayerState(Handle);
            if (state.HasHealth == 0) throw new GameEntityUnavailableException("Player has no health stat");
            return state.MaxHealth;
        }
    }

    public bool TryGetMaxHealth(out float maxHealth)
    {
        if (SlForgeGame.TryReadPlayerState(Handle, out var state) && state.HasHealth != 0)
        {
            maxHealth = state.MaxHealth;
            return true;
        }
        maxHealth = 0;
        return false;
    }

    public void SetMaxHealth(float value) => SlForgeGame.SetPlayerMaxHealth(Handle, value);

    public bool TrySetMaxHealth(float value)
    {
        try { SetMaxHealth(value); return true; }
        catch (GameEntityUnavailableException) { return false; }
    }

    /// <summary>
    /// Sets health using the existing native semantics, including host validation and
    /// replication. This is not a request to apply damage, and has no implicit healing rule.
    /// </summary>
    public void SetHealth(float value)
    {
        if (!float.IsFinite(value)) throw new ArgumentOutOfRangeException(nameof(value));
        SlForgeGame.SetPlayerHealth(Handle, value);
    }

    public bool TrySetHealth(float value)
    {
        try { SetHealth(value); return true; }
        catch (GameEntityUnavailableException) { return false; }
    }

    public bool Equals(Stats other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is Stats other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(Stats left, Stats right) => left.Handle == right.Handle;
    public static bool operator !=(Stats left, Stats right) => left.Handle != right.Handle;
}
