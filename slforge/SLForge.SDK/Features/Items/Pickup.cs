using System.Numerics;

namespace SLForge.SDK;

/// <summary>
/// One authoritative pickup: a generational network-object handle plus the fields
/// captured when this value was created. Re-read with <see cref="TryRefresh"/> after
/// other code may have moved, locked or destroyed it. The item serial alone is not
/// an identity and may be reused after the pickup is gone.
/// </summary>
public readonly record struct Pickup(EntityHandle Handle, ItemTypeId Type, ushort Serial,
    Vector3 Position, Quaternion Rotation, bool IsLocked, ushort? SavedAmmo)
{
    public uint NetId => Handle.Id;

    internal static Pickup From(PickupStateNativeV1 raw) => new(raw.Handle, (ItemTypeId)raw.ItemType,
        checked((ushort)raw.Serial), new(raw.PositionX, raw.PositionY, raw.PositionZ),
        new(raw.RotationX, raw.RotationY, raw.RotationZ, raw.RotationW), raw.Locked != 0,
        raw.SavedAmmo < 0 ? null : checked((ushort)raw.SavedAmmo));

    public bool Exists => TryRefresh(out _);

    public bool TryRefresh(out Pickup fresh)
    {
        foreach (var candidate in Pickups.List)
        {
            if (candidate.Handle == Handle)
            {
                fresh = candidate;
                return true;
            }
        }
        fresh = default;
        return false;
    }

    public Pickup Refresh() => TryRefresh(out var fresh) ? fresh
        : throw new GameEntityUnavailableException($"Pickup object {Handle} is unavailable");

    public bool TryDestroy() => SlForgeGame.DestroyPickup(Handle);

    public void Destroy()
    {
        if (!TryDestroy())
            throw new GameEntityUnavailableException($"Pickup object {Handle} is unavailable");
    }
}

public static class Pickups
{
    /// <summary>All pickups reported by the host at call time.</summary>
    public static IReadOnlyList<Pickup> List => SlForgeGame.ReadPickups();

    public static Pickup Get(EntityHandle handle) =>
        TryGet(handle, out var pickup) ? pickup
        : throw new GameEntityUnavailableException($"Pickup object {handle} is unavailable");

    public static bool TryGet(EntityHandle handle, out Pickup pickup)
    {
        foreach (var candidate in List)
        {
            if (candidate.Handle == handle)
            {
                pickup = candidate;
                return true;
            }
        }
        pickup = default;
        return false;
    }

    public static bool TrySpawn(ItemTypeId type, Vector3 position, Quaternion rotation, out Pickup pickup)
    {
        bool ok = SlForgeGame.SpawnPickup(type, position, rotation, out var obj);
        // Serial and lock state are unknown until the host reports the pickup; refresh before trusting them.
        pickup = ok ? new Pickup(obj.Handle, type, 0, position, rotation, false, null) : default;
        if (ok && TryGet(obj.Handle, out var fresh))
            pickup = fresh;
        return ok;
    }

    public static bool TryDestroy(GameObject pickup) => SlForgeGame.DestroyPickup(pickup.Handle);
}
