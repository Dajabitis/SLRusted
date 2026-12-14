using System.Numerics;

namespace SLForge.SDK.Features.Items;

/// <summary>
/// One live custom item instance: the native serial plus the generation
/// stamped at spawn. The pair is the stable identity — it survives
/// drop/pickup transfers, and stays rejected after the instance is
/// destroyed, its owner plugin unloads/reloads, or the round restarts
/// (a wrapped serial can never alias a stale handle).
/// </summary>
public readonly struct CustomItemInstance : IEquatable<CustomItemInstance>
{
    public ushort Serial { get; }
    public ulong Generation { get; }
    public string TypeId { get; }

    internal CustomItemInstance(ushort serial, ulong generation, string typeId)
    {
        Serial = serial;
        Generation = generation;
        TypeId = typeId;
    }

    public bool IsAssigned => Serial != 0 && Generation != 0;

    /// <summary>True while the instance is live under this generation.</summary>
    public bool Exists => IsAssigned && SlForgeGame.TryCustomItemTypeOf(Serial, Generation, out _);

    /// <summary>State of this exact item across transfers. Throws after it is consumed or retired.</summary>
    public string State
    {
        get => GetState();
        set => SetState(value);
    }

    /// <summary>Reads the plugin-owned state. False for stale handles; context errors throw.</summary>
    public bool TryGetState(out string state)
    {
        state = string.Empty;
        return IsAssigned && SlForgeGame.TryCustomItemGetState(Serial, Generation, out state);
    }

    /// <summary>Reads the plugin-owned state; throws when the handle is stale.</summary>
    public string GetState() => TryGetState(out var state) ? state
        : throw new GameEntityUnavailableException($"Custom item instance serial {Serial} generation {Generation} is unavailable");

    /// <summary>Replaces the plugin-owned state (at most 16384 UTF-8 bytes, no NUL). False for stale handles.</summary>
    public bool TrySetState(string state) =>
        IsAssigned && SlForgeGame.CustomItemSetState(Serial, Generation, state);

    /// <summary>Replaces the plugin-owned state; throws when the handle is stale.</summary>
    public void SetState(string state)
    {
        if (!TrySetState(state))
            throw new GameEntityUnavailableException($"Custom item instance serial {Serial} generation {Generation} is unavailable");
    }

    /// <summary>Destroys the underlying item (inventory removal or pickup retirement). False for stale handles.</summary>
    public bool TryDestroy() => IsAssigned && SlForgeGame.CustomItemDestroy(Serial, Generation);

    /// <summary>Destroys the underlying item; throws when the handle is stale.</summary>
    public void Destroy()
    {
        if (!TryDestroy())
            throw new GameEntityUnavailableException($"Custom item instance serial {Serial} generation {Generation} is unavailable");
    }

    public bool Equals(CustomItemInstance other) =>
        Serial == other.Serial && Generation == other.Generation;

    public override bool Equals(object? obj) => obj is CustomItemInstance other && Equals(other);

    public override int GetHashCode() => HashCode.Combine(Serial, Generation);

    public static bool operator ==(CustomItemInstance left, CustomItemInstance right) => left.Equals(right);

    public static bool operator !=(CustomItemInstance left, CustomItemInstance right) => !left.Equals(right);

    public override string ToString() => $"Custom item '{TypeId}' serial {Serial} generation {Generation}";
}

/// <summary>
/// A live custom item type registration. Disposing unregisters the type and
/// destroys its live instances; unloading/reloading the owning plugin does
/// the same for every registration it made.
/// </summary>
public sealed class CustomItemType : IDisposable
{
    Func<CustomItemType, bool>? unregister;

    internal CustomItemType(string id, ItemTypeId appearance, ulong generation,
        Func<CustomItemType, bool> unregister)
    {
        Id = id;
        Appearance = appearance;
        Generation = generation;
        this.unregister = unregister;
    }

    /// <summary>Detaches the host callback without unregistering (generation teardown).</summary>
    internal void Detach() => unregister = null;

    public string Id { get; }
    /// <summary>The vanilla type clients see for instances of this custom type.</summary>
    public ItemTypeId Appearance { get; }
    /// <summary>Owner-scoped registration generation (increases on every re-registration).</summary>
    public ulong Generation { get; }

    /// <summary>
    /// Unregisters the type and destroys its live instances. False when
    /// already unregistered, detached by generation teardown, or the host
    /// call failed (retryable: the callback stays armed on failure).
    /// </summary>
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

/// <summary>Spawning and observation of custom item instances.</summary>
public static class CustomItems
{
    /// <summary>Gives a fresh instance of a registered type to a player through the normal give path.</summary>
    public static bool TrySpawnToPlayer(Player player, string typeId, out CustomItemInstance instance)
    {
        ArgumentNullException.ThrowIfNull(player);
        bool ok = SlForgeGame.CustomItemSpawnToPlayer(player.Handle, typeId, out var serial, out var generation);
        instance = ok ? new(serial, generation, typeId) : default;
        return ok;
    }

    public static CustomItemInstance SpawnToPlayer(Player player, string typeId) =>
        TrySpawnToPlayer(player, typeId, out var instance) ? instance
        : throw new GameEntityUnavailableException($"Custom item type '{typeId}' could not be spawned for this player");

    /// <summary>Spawns a fresh instance as a world pickup with the vanilla appearance type's model/state.</summary>
    public static bool TrySpawnWorld(string typeId, Vector3 position, Quaternion rotation, out CustomItemInstance instance)
    {
        bool ok = SlForgeGame.CustomItemSpawnWorld(typeId, position, rotation, out var serial, out var generation);
        instance = ok ? new(serial, generation, typeId) : default;
        return ok;
    }

    public static CustomItemInstance SpawnWorld(string typeId, Vector3 position, Quaternion rotation) =>
        TrySpawnWorld(typeId, position, rotation, out var instance) ? instance
        : throw new GameEntityUnavailableException($"Custom item type '{typeId}' could not be spawned in the world");

    /// <summary>
    /// Observation-only lookup of the custom type behind a serial (no
    /// generation check — for enriching item events, never identity proof).
    /// </summary>
    public static bool TryGetTypeId(ushort serial, out string typeId) =>
        SlForgeGame.TryCustomItemTypeOf(serial, 0, out typeId);
}
