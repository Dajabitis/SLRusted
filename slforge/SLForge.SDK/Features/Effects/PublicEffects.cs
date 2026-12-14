using ContentPlugin = SLForge.SDK.Plugin.Plugin;

namespace SLForge.SDK.Features.Effects;

/// <summary>
/// One behavior object per applied stack. Gameplay callbacks run in the next safe
/// owner-command phase, not inside a borrowed game event. Use fields for local
/// behavior and State for an opaque value shared with the native effect instance.
/// </summary>
public abstract class CustomEffect
{
    public virtual string Id => GetType().Name;
    public abstract float TickInterval { get; }
    protected ContentPlugin Plugin { get; private set; } = null!;
    /// <summary>Delivery validates the current life before setup and ticks. Removal can run
    /// after a role replacement; it must never hand a new life to the old behavior.</summary>
    public Player Player => RemovalCause is null ? Instance.Owner
        : TryGetPlayer(out var player) ? player
        : throw new GameEntityUnavailableException("The effect's original player is no longer available");
    public CustomEffectInstance Instance { get; private set; }
    public float Intensity { get; private set; }
    public float RemainingSeconds { get; private set; }
    public CustomEffectRemovedCause? RemovalCause { get; private set; }

    /// <summary>Native state is available only while the stack is live, not after removal.</summary>
    public string State
    {
        get => Instance.ReadSnapshot().State;
        set => Instance.SetState(value);
    }

    /// <summary>Called after binding one live stack. If setup throws, its callbacks are retired.</summary>
    public virtual void OnApplied() { }
    /// <summary>Uses the interval's captured intensity and duration. A final tick can
    /// coincide with expiry; use those values or local fields, not live State, then.</summary>
    public virtual void OnTick() { }
    /// <summary>Use TryGetPlayer before addressing a player who may have left or switched roles.</summary>
    public virtual void OnRemoved() { }

    public bool TryGetPlayer(out Player player)
    {
        player = default;
        if (!Instance.IsAssigned || RemovalCause is CustomEffectRemovedCause.Disconnected
            or CustomEffectRemovedCause.RoleChanged or CustomEffectRemovedCause.RoundRestarted)
            return false;
        if (!Instance.Owner.TryReadIncarnation(out var incarnation) || incarnation != Instance.Incarnation)
            return false;
        player = Instance.Owner;
        return true;
    }

    internal void Start(ContentPlugin plugin, CustomEffectInstance instance, CustomEffectAppliedEvent ev)
    {
        Plugin = plugin;
        Instance = instance;
        Intensity = ev.Intensity;
        RemainingSeconds = ev.DurationSeconds;
        OnApplied();
    }

    internal void Tick(CustomEffectTickedEvent ev)
    {
        Intensity = ev.Intensity;
        RemainingSeconds = ev.RemainingSeconds;
        OnTick();
    }

    internal void End(CustomEffectRemovedCause cause)
    {
        RemovalCause = cause;
        RemainingSeconds = 0;
        OnRemoved();
    }
}

internal static class EffectKind<T> where T : CustomEffect, new()
{
    internal static readonly string Id;
    internal static readonly float Interval;

    static EffectKind()
    {
        var definition = new T();
        Id = definition.Id;
        Interval = definition.TickInterval;
    }
}

public readonly partial struct Effects
{
    /// <summary>Apply a new independent stack. Only user callbacks determine its behavior.</summary>
    public CustomEffectInstance Apply<T>(float duration, float intensity = 1, string state = "")
        where T : CustomEffect, new() =>
        CustomEffects.Apply(Owner, EffectKind<T>.Id, intensity, duration, 0, state);

    /// <summary>False for cancellation, missing registration or unavailable player.</summary>
    public bool TryApply<T>(float duration, out CustomEffectInstance instance,
        float intensity = 1, string state = "") where T : CustomEffect, new() =>
        CustomEffects.TryApply(Owner, EffectKind<T>.Id, intensity, duration, 0, state, out instance);

    public IReadOnlyList<CustomEffectInstance> GetAll<T>() where T : CustomEffect, new() =>
        CustomEffects.GetInstances(Owner, EffectKind<T>.Id);

    public bool Has<T>() where T : CustomEffect, new() => GetAll<T>().Count != 0;

    /// <summary>Remove all current stacks of this type. Returns the actual number removed.</summary>
    public int Remove<T>() where T : CustomEffect, new()
    {
        int count = 0;
        foreach (var stack in GetAll<T>())
            if (stack.TryRemove()) count++;
        return count;
    }
}
