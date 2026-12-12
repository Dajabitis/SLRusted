namespace SLForge.SDK;

/// <summary>Exact server effect class/GameObject names. Not client-only visual overrides.</summary>
public readonly struct PlayerEffects
{
    public EntityHandle Handle { get; }
    internal PlayerEffects(EntityHandle handle) => Handle = handle;
    public bool TryGetIntensity(string name, out byte intensity) => SlForgeGame.TryEffectIntensity(Handle, name, out intensity);
    public byte GetIntensity(string name) => TryGetIntensity(name, out var intensity) ? intensity
        : throw new GameEntityUnavailableException("Player or effect is unavailable");
    public bool IsEnabled(string name) => GetIntensity(name) != 0;
    /// <summary>Requests a native effect. Its own restrictions and clamping still apply. Zero duration uses server semantics.</summary>
    public bool TrySet(string name, byte intensity, float duration = 0) => SlForgeGame.SetEffect(Handle, name, intensity, duration);
    public bool TryEnable(string name, float duration = 0) => TrySet(name, 1, duration);
    public bool TryDisable(string name) => TrySet(name, 0);
    public bool TryGetIntensity(EffectType effect,out byte intensity) => TryGetIntensity(EffectNames.Exact(effect),out intensity);
    public byte GetIntensity(EffectType effect) => GetIntensity(EffectNames.Exact(effect));
    public bool IsEnabled(EffectType effect) => IsEnabled(EffectNames.Exact(effect));
    public bool TrySet(EffectType effect,byte intensity,float duration=0) => TrySet(EffectNames.Exact(effect),intensity,duration);
    public bool TryEnable(EffectType effect,float duration=0) => TryEnable(EffectNames.Exact(effect),duration);
    public bool TryDisable(EffectType effect) => TryDisable(EffectNames.Exact(effect));
    public bool TryClear() => SlForgeGame.ClearEffects(Handle);
}
