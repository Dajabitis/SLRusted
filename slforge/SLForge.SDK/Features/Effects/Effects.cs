namespace SLForge.SDK.Features.Effects;

/// <summary>
/// One effect instance on one player: the player generation plus the exact server
/// effect name. The typed <see cref="EffectType"/> overloads cover the known 15.0
/// effects; the string overloads accept any exact server effect class name.
/// </summary>
public readonly struct Effect : IEquatable<Effect>
{
    public Player Owner { get; }
    public string Name { get; }

    internal Effect(Player owner, string name)
    {
        Owner = owner;
        Name = name;
    }

    public bool TryGetIntensity(out byte intensity) => Owner.Effects.TryGetIntensity(Name, out intensity);

    public byte Intensity => Owner.Effects.GetIntensity(Name);
    public bool IsEnabled => Intensity != 0;

    /// <summary>Requests a native effect. Its own restrictions and clamping still apply. Zero duration uses server semantics.</summary>
    public bool TrySet(byte intensity, float duration = 0) => Owner.Effects.TrySet(Name, intensity, duration);

    public void Set(byte intensity, float duration = 0)
    {
        if (!TrySet(intensity, duration))
            throw new GameEntityUnavailableException($"Effect {Name} cannot be set on this player");
    }

    public bool TryEnable(float duration = 0) => TrySet(1, duration);
    public void Enable(float duration = 0) => Set(1, duration);
    public bool TryDisable() => TrySet(0);
    public void Disable() => Set(0);

    /// <summary>The known typed effect for this exact name, or null for server-only names.</summary>
    public EffectType? Type => EffectNames.TryExact(Name);

    public bool Equals(Effect other) => Owner.Handle.Equals(other.Owner.Handle) &&
        string.Equals(Name, other.Name, StringComparison.Ordinal);
    public override bool Equals(object? obj) => obj is Effect other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Owner.Handle, Name);
    public static bool operator ==(Effect left, Effect right) => left.Equals(right);
    public static bool operator !=(Effect left, Effect right) => !left.Equals(right);
    public override string ToString() => $"Effect {Name} on player {Owner.PlayerId}";
}

/// <summary>Exact server effect class/GameObject names. Not client-only visual overrides.</summary>
public readonly partial struct Effects : IEquatable<Effects>
{
    readonly Player? carriedOwner;
    public EntityHandle Handle { get; }
    internal Effects(EntityHandle handle) => Handle = handle;
    internal Effects(Player owner)
    {
        carriedOwner = owner;
        Handle = owner.Handle;
    }

    private Player Owner => carriedOwner ?? (global::SLForge.SDK.Features.Players.Players.TryGet(Handle, out var player)
        ? player : throw new GameEntityUnavailableException($"Player handle {Handle} is unavailable"));

    public Effect this[string name] => new(Owner, name);
    public Effect this[EffectType effect] => new(Owner, EffectNames.Exact(effect));

    public bool TryGetIntensity(string name, out byte intensity) => SlForgeGame.TryEffectIntensity(Handle, name, out intensity);
    public byte GetIntensity(string name) => TryGetIntensity(name, out var intensity) ? intensity
        : throw new GameEntityUnavailableException("Player or effect is unavailable");
    public bool IsEnabled(string name) =>
        TryGetIntensity(name, out var intensity) && intensity != 0;

    /// <summary>Requests a native effect. Its own restrictions and clamping still apply. Zero duration uses server semantics.</summary>
    public bool TrySet(string name, byte intensity, float duration = 0) => SlForgeGame.SetEffect(Handle, name, intensity, duration);

    /// <summary>As <see cref="TrySet"/>, but adds to the time the effect has.</summary>
    public bool TryExtend(string name, byte intensity, float duration) => SlForgeGame.ExtendEffect(Handle, name, intensity, duration);

    /// <summary>Changes only the intensity. An effect switched off this way and on again goes on for the time it had left.</summary>
    public bool TrySetIntensity(string name, byte intensity) => SlForgeGame.AssignEffect(Handle, name, intensity);
    /// <summary>Ends an effect. While <see cref="World.DecisionKinds.RoleEffects"/> waits, what the new role has brought stays.</summary>
    public bool TryEnd(string name) => SlForgeGame.EndEffect(Handle, name);

    public void Set(string name, byte intensity, float duration = 0)
    {
        if (!TrySet(name, intensity, duration))
            throw new GameEntityUnavailableException($"Effect {name} cannot be set on this player");
    }

    public bool TryEnable(string name, float duration = 0) => TrySet(name, 1, duration);
    public void Enable(string name, float duration = 0) => Set(name, 1, duration);
    public bool TryDisable(string name) => TrySet(name, 0);
    public void Disable(string name) => Set(name, 0);

    public bool TryGetIntensity(EffectType effect, out byte intensity) => TryGetIntensity(EffectNames.Exact(effect), out intensity);
    public byte GetIntensity(EffectType effect) => GetIntensity(EffectNames.Exact(effect));
    public bool IsEnabled(EffectType effect) => IsEnabled(EffectNames.Exact(effect));
    public bool TrySet(EffectType effect, byte intensity, float duration = 0) => TrySet(EffectNames.Exact(effect), intensity, duration);

    public void Set(EffectType effect, byte intensity, float duration = 0) => Set(EffectNames.Exact(effect), intensity, duration);

    public bool TryEnable(EffectType effect, float duration = 0) => TryEnable(EffectNames.Exact(effect), duration);
    public void Enable(EffectType effect, float duration = 0) => Set(effect, 1, duration);
    public bool TryDisable(EffectType effect) => TryDisable(EffectNames.Exact(effect));
    public void Disable(EffectType effect) => Set(effect, 0);
    public bool TryClear() => SlForgeGame.ClearEffects(Handle);

    public void Clear()
    {
        if (!TryClear())
            throw new GameEntityUnavailableException("Effects cannot be cleared for this player");
    }

    public bool Equals(Effects other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is Effects other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(Effects left, Effects right) => left.Handle == right.Handle;
    public static bool operator !=(Effects left, Effects right) => left.Handle != right.Handle;
}
