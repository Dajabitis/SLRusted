namespace SLForge.SDK.Features.Effects;

/// <summary>Live snapshot of one custom effect instance.</summary>
public readonly record struct CustomEffectSnapshot(string TypeId, float Intensity,
    float RemainingSeconds, float HealPerSecond, string State);

/// <summary>
/// One live custom effect instance: the holder generation (connection
/// incarnation) plus the process-unique instance generation. The pair is
/// rejected after expiry/removal, role change, disconnect, round restart,
/// or owner unload/reload — stale handles never alias a new instance.
/// </summary>
public readonly struct CustomEffectInstance : IEquatable<CustomEffectInstance>
{
    public Player Owner { get; }
    public ulong Incarnation { get; }
    public ulong Generation { get; }
    public string TypeId { get; }

    internal CustomEffectInstance(Player owner, ulong incarnation, ulong generation, string typeId)
    {
        Owner = owner;
        Incarnation = incarnation;
        Generation = generation;
        TypeId = typeId;
    }

    public bool IsAssigned => Generation != 0;

    /// <summary>True while the instance is live under this generation.</summary>
    public bool Exists => IsAssigned && TryReadSnapshot(out _);

    public bool TryReadSnapshot(out CustomEffectSnapshot snapshot)
    {
        snapshot = default;
        if (!IsAssigned) return false;
        if (!SlForgeGame.TryCustomEffectInfo(Owner.Handle, Incarnation, Generation,
                out var intensity, out var remaining, out var heal, out var state))
            return false;
        snapshot = new(TypeId, intensity, remaining, heal, state);
        return true;
    }

    /// <summary>Reads live parameters/state; throws when the handle is stale.</summary>
    public CustomEffectSnapshot ReadSnapshot() => TryReadSnapshot(out var snapshot) ? snapshot
        : throw new GameEntityUnavailableException($"Custom effect instance '{TypeId}' generation {Generation} is unavailable");

    public bool TryGetState(out string state)
    {
        state = string.Empty;
        return TryReadSnapshot(out var snapshot) && (state = snapshot.State) is not null;
    }

    public bool TrySetState(string state) =>
        IsAssigned && SlForgeGame.CustomEffectSetState(Owner.Handle, Incarnation, Generation, state);

    public void SetState(string state)
    {
        if (!TrySetState(state))
            throw new GameEntityUnavailableException($"Custom effect instance '{TypeId}' generation {Generation} is unavailable");
    }

    /// <summary>Update intensity and duration without changing the existing rate or state.</summary>
    public bool TryUpdateParams(float intensity, float durationSeconds) =>
        TryReadSnapshot(out var snapshot)
            && TryUpdateParams(intensity, durationSeconds, snapshot.HealPerSecond);

    public void UpdateParams(float intensity, float durationSeconds)
    {
        if (!TryUpdateParams(intensity, durationSeconds))
            throw new GameEntityUnavailableException($"Custom effect instance '{TypeId}' generation {Generation} is unavailable");
    }

    /// <summary>Compatibility overload that also changes the native healing rate.</summary>
    public bool TryUpdateParams(float intensity, float durationSeconds, float healPerSecond) =>
        IsAssigned && SlForgeGame.CustomEffectUpdateParams(Owner.Handle, Incarnation, Generation,
            intensity, durationSeconds, healPerSecond);

    public void UpdateParams(float intensity, float durationSeconds, float healPerSecond)
    {
        if (!TryUpdateParams(intensity, durationSeconds, healPerSecond))
            throw new GameEntityUnavailableException($"Custom effect instance '{TypeId}' generation {Generation} is unavailable");
    }

    /// <summary>Extend this stack without changing its rate, intensity, cadence or state.</summary>
    public bool TryExtend(float seconds)
    {
        if (!float.IsFinite(seconds) || seconds <= 0)
            throw new ArgumentOutOfRangeException(nameof(seconds));
        return TryReadSnapshot(out var snapshot)
            && TryUpdateParams(snapshot.Intensity, snapshot.RemainingSeconds + seconds, snapshot.HealPerSecond);
    }

    /// <summary>Removes the instance manually. False for stale handles.</summary>
    public bool TryRemove() =>
        IsAssigned && SlForgeGame.CustomEffectRemove(Owner.Handle, Incarnation, Generation);

    public void Remove()
    {
        if (!TryRemove())
            throw new GameEntityUnavailableException($"Custom effect instance '{TypeId}' generation {Generation} is unavailable");
    }

    public bool Equals(CustomEffectInstance other) =>
        Owner.Handle.Equals(other.Owner.Handle) && Incarnation == other.Incarnation && Generation == other.Generation;

    public override bool Equals(object? obj) => obj is CustomEffectInstance other && Equals(other);

    public override int GetHashCode() => HashCode.Combine(Owner.Handle, Incarnation, Generation);

    public static bool operator ==(CustomEffectInstance left, CustomEffectInstance right) => left.Equals(right);

    public static bool operator !=(CustomEffectInstance left, CustomEffectInstance right) => !left.Equals(right);

    public override string ToString() => $"Custom effect '{TypeId}' generation {Generation} on player {Owner.PlayerId}";
}

/// <summary>
/// A live custom effect type registration. Disposing unregisters the type
/// and removes its live instances; unloading/reloading the owning plugin
/// does the same for every registration it made.
/// </summary>
public sealed class CustomEffectType : IDisposable
{
    Func<CustomEffectType, bool>? unregister;

    internal CustomEffectType(string id, ulong generation, float tickIntervalSeconds,
        Func<CustomEffectType, bool> unregister)
    {
        Id = id;
        Generation = generation;
        TickIntervalSeconds = tickIntervalSeconds;
        this.unregister = unregister;
    }

    public string Id { get; }
    public ulong Generation { get; }
    public float TickIntervalSeconds { get; }

    internal void Detach() => unregister = null;

    /// <summary>Unregisters the type and removes its live instances. False when already unregistered/detached, or the host call failed (retryable).</summary>
    public bool Unregister()
    {
        var callback = unregister;
        if (callback is null) return false;
        if (!callback(this)) return false;
        unregister = null;
        return true;
    }

    public void Dispose() => Unregister();
}

/// <summary>Applying custom effect instances (server-only; no client-visible effect id exists).</summary>
public static class CustomEffects
{
    /// <summary>Independent stacks of a type in application order.</summary>
    public static IReadOnlyList<CustomEffectInstance> GetInstances(Player player, string typeId)
    {
        if (!player.TryReadIncarnation(out var incarnation))
            return Array.Empty<CustomEffectInstance>();
        var generations = SlForgeGame.CustomEffectList(player.Handle, incarnation, typeId);
        return Array.AsReadOnly(Array.ConvertAll(generations,
            g => new CustomEffectInstance(player, incarnation, g, typeId)));
    }

    /// <summary>
    /// Adds an independent stack to a living player. Handlers of the
    /// typed <c>BeforeCustomEffectApplied</c> event may cancel or adjust the
    /// parameters before the instance exists.
    /// </summary>
    public static bool TryApply(Player player, string typeId, float intensity,
        float durationSeconds, out CustomEffectInstance instance, string state = "") =>
        TryApply(player, typeId, intensity, durationSeconds, 0, state, out instance);

    /// <summary>Compatibility overload for effects using the native healing rate.</summary>
    public static bool TryApply(Player player, string typeId, float intensity,
        float durationSeconds, float healPerSecond, string state, out CustomEffectInstance instance)
    {
        instance = default;
        if (!player.TryReadIncarnation(out ulong incarnation))
            return false;
        if (!SlForgeGame.CustomEffectApply(player.Handle, typeId, intensity, durationSeconds,
                healPerSecond, state, out ulong generation))
            return false;
        instance = new(player, incarnation, generation, typeId);
        return true;
    }

    public static CustomEffectInstance Apply(Player player, string typeId, float intensity,
        float durationSeconds, float healPerSecond = 0, string state = "") =>
        TryApply(player, typeId, intensity, durationSeconds, healPerSecond, state, out var instance) ? instance
        : throw new GameEntityUnavailableException($"Custom effect type '{typeId}' could not be applied to this player");
}
