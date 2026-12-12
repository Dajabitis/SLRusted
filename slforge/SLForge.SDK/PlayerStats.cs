namespace SLForge.SDK;

/// <summary>Handle-backed view of the currently supported player statistics.</summary>
public readonly struct PlayerStats
{
    public EntityHandle Handle { get; }
    internal PlayerStats(EntityHandle handle) => Handle = handle;

    /// <summary>Heals up to a fraction of max health without lowering existing health.</summary>
    public bool TryHeal(float amount, float maxHealthFraction = 1) => SlForgeGame.AddHealth(Handle, amount, maxHealthFraction);
    /// <summary>Uses the authoritative admin kill damage path, not SetHealth(0).</summary>
    public bool TryKill() => SlForgeGame.Kill(Handle);

    public bool TryReadCombat(out CombatStatsSnapshot state) => SlForgeGame.TryCombatStats(Handle, out state);
    public CombatStatsSnapshot ReadCombat() => TryReadCombat(out var state) ? state
        : throw new GameEntityUnavailableException("Player has no combat health state");
    public float HumeShield => ReadCombat().HumeShield;
    public float ArtificialHealth => ReadCombat().ArtificialHealth;

    public float Health => SlForgeGame.GetPlayerHealth(Handle);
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
    public void SetMaxHealth(float value) => SlForgeGame.SetPlayerMaxHealth(Handle, value);

    /// <summary>
    /// Sets health using the existing native semantics, including host validation and
    /// replication. This is not a request to apply damage, and has no implicit healing rule.
    /// </summary>
    public void SetHealth(float value) => SlForgeGame.SetPlayerHealth(Handle, value);
}
