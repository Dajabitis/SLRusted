using System.Numerics;

namespace SLForge.SDK.Features.Items;

/// <summary>Captured pickup observation. The item serial alone is not an identity and may be reused.</summary>
public readonly record struct PickupSnapshot(EntityHandle Handle, ItemTypeId Type, ushort Serial,
    Vector3 Position, Quaternion Rotation, bool IsLocked, ushort? SavedAmmo)
{
    public uint NetId => Handle.Id;
    internal static PickupSnapshot From(PickupStateNative raw) => new(raw.Handle, (ItemTypeId)raw.ItemType,
        checked((ushort)raw.Serial), new(raw.PositionX, raw.PositionY, raw.PositionZ),
        new(raw.RotationX, raw.RotationY, raw.RotationZ, raw.RotationW), raw.Locked != 0,
        raw.SavedAmmo < 0 ? null : checked((ushort)raw.SavedAmmo));
}

/// <summary>
/// One authoritative pickup: a generational network-object handle. Identity equality
/// uses only the handle; captured fields live in <see cref="Snapshot"/> and go stale —
/// re-read with <see cref="TryRefresh"/>.
/// </summary>
public readonly struct Pickup : IEquatable<Pickup>
{
    readonly PickupSnapshot snapshot;
    internal Pickup(PickupSnapshot snapshot) => this.snapshot = snapshot;

    public PickupSnapshot Snapshot => snapshot;
    public EntityHandle Handle => snapshot.Handle;
    public ItemTypeId Type => snapshot.Type;
    public ushort Serial => snapshot.Serial;
    public Vector3 Position => snapshot.Position;
    public Quaternion Rotation => snapshot.Rotation;
    public bool IsLocked => snapshot.IsLocked;
    public ushort? SavedAmmo => snapshot.SavedAmmo;
    public uint NetId => snapshot.NetId;
    public bool IsAssigned => Handle.IsAssigned;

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

    public bool Equals(Pickup other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is Pickup other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(Pickup left, Pickup right) => left.Equals(right);
    public static bool operator !=(Pickup left, Pickup right) => !left.Equals(right);
    public override string ToString() => $"Pickup {Handle} ({Type})";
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

    /// <summary>
    /// Spawns a pickup. On success the returned facade carries a fresh host observation
    /// when gameplay observations are supported and the host already lists it;
    /// otherwise the requested type/pose with serial 0
    /// (unknown until <see cref="Pickup.TryRefresh"/> succeeds) — never trust Serial 0.
    /// </summary>
    public static bool TrySpawn(ItemTypeId type, Vector3 position, Quaternion rotation, out Pickup pickup)
    {
        bool ok = SlForgeGame.SpawnPickup(type, position, rotation, out var obj);
        pickup = ok ? new Pickup(new PickupSnapshot(obj.Handle, type, 0, position, rotation, false, null)) : default;
        if (ok && SlForgeGame.HasGameplayApiV1 && TryGet(obj.Handle, out var fresh))
            pickup = fresh;
        return ok;
    }

    public static Pickup Spawn(ItemTypeId type, Vector3 position, Quaternion rotation) =>
        TrySpawn(type, position, rotation, out var pickup) ? pickup
        : throw new GameEntityUnavailableException($"Pickup of type {(int)type} could not be spawned");

    public static bool TryDestroy(GameObject pickup) => SlForgeGame.DestroyPickup(pickup.Handle);
}
