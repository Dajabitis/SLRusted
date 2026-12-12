namespace SLForge.SDK;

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
    public bool TryDisable() => TrySet(0);

    public bool Equals(Effect other) => Owner.Handle.Equals(other.Owner.Handle) &&
        string.Equals(Name, other.Name, StringComparison.Ordinal);
    public override bool Equals(object? obj) => obj is Effect other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Owner.Handle, Name);
    public static bool operator ==(Effect left, Effect right) => left.Equals(right);
    public static bool operator !=(Effect left, Effect right) => !left.Equals(right);
    public override string ToString() => $"Effect {Name} on player {Owner.PlayerId}";
}

/// <summary>Exact server effect class/GameObject names. Not client-only visual overrides.</summary>
public readonly struct Effects
{
    public EntityHandle Handle { get; }
    internal Effects(EntityHandle handle) => Handle = handle;

    private Player Owner => Players.TryGet(Handle, out var player)
        ? player : throw new GameEntityUnavailableException($"Player handle {Handle} is unavailable");

    public Effect this[string name] => new(Owner, name);
    public Effect this[EffectType effect] => new(Owner, EffectNames.Exact(effect));

    public bool TryGetIntensity(string name, out byte intensity) => SlForgeGame.TryEffectIntensity(Handle, name, out intensity);
    public byte GetIntensity(string name) => TryGetIntensity(name, out var intensity) ? intensity
        : throw new GameEntityUnavailableException("Player or effect is unavailable");
    public bool IsEnabled(string name) => GetIntensity(name) != 0;

    /// <summary>Requests a native effect. Its own restrictions and clamping still apply. Zero duration uses server semantics.</summary>
    public bool TrySet(string name, byte intensity, float duration = 0) => SlForgeGame.SetEffect(Handle, name, intensity, duration);

    public void Set(string name, byte intensity, float duration = 0)
    {
        if (!TrySet(name, intensity, duration))
            throw new GameEntityUnavailableException($"Effect {name} cannot be set on this player");
    }

    public bool TryEnable(string name, float duration = 0) => TrySet(name, 1, duration);
    public bool TryDisable(string name) => TrySet(name, 0);

    public bool TryGetIntensity(EffectType effect, out byte intensity) => TryGetIntensity(EffectNames.Exact(effect), out intensity);
    public byte GetIntensity(EffectType effect) => GetIntensity(EffectNames.Exact(effect));
    public bool IsEnabled(EffectType effect) => IsEnabled(EffectNames.Exact(effect));
    public bool TrySet(EffectType effect, byte intensity, float duration = 0) => TrySet(EffectNames.Exact(effect), intensity, duration);

    public void Set(EffectType effect, byte intensity, float duration = 0) => Set(EffectNames.Exact(effect), intensity, duration);

    public bool TryEnable(EffectType effect, float duration = 0) => TryEnable(EffectNames.Exact(effect), duration);
    public bool TryDisable(EffectType effect) => TryDisable(EffectNames.Exact(effect));
    public bool TryClear() => SlForgeGame.ClearEffects(Handle);

    public void Clear()
    {
        if (!TryClear())
            throw new GameEntityUnavailableException("Effects cannot be cleared for this player");
    }
}
