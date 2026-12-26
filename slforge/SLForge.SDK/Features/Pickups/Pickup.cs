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

internal enum PickupChange { Position, Rotation, Velocity, AngularVelocity, Locked, Weight, Ammo }

/// <summary>How a pickup moves, and what else is known of it. The code is 0 for anything but a firearm,
/// the room -1 for none.</summary>
public readonly record struct PickupDetails(Vector3 Velocity, Vector3 AngularVelocity, float Weight, bool IsInUse, uint AttachmentCode,
    int Room)
{
    internal static PickupDetails From(int[] raw)
    {
        float At(int index) => BitConverter.Int32BitsToSingle(raw[index]);
        return new(new(At(0), At(1), At(2)), new(At(3), At(4), At(5)), At(6), raw[7] != 0, unchecked((uint)raw[8]), raw[9]);
    }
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

    public bool TryReadDetails(out PickupDetails details)
    {
        int[] raw = IsAssigned ? SlForgeGame.ReadPickupDetails(Handle) : [];
        details = raw.Length == 0 ? default : PickupDetails.From(raw);
        return raw.Length != 0;
    }

    public bool TrySetPosition(Vector3 at) => SlForgeGame.ChangePickup(Handle, PickupChange.Position, at.X, at.Y, at.Z);
    public bool TrySetRotation(Quaternion to) => SlForgeGame.ChangePickup(Handle, PickupChange.Rotation, to.X, to.Y, to.Z, to.W);
    public bool TrySetVelocity(Vector3 speed) => SlForgeGame.ChangePickup(Handle, PickupChange.Velocity, speed.X, speed.Y, speed.Z);
    public bool TrySetAngularVelocity(Vector3 spin) =>
        SlForgeGame.ChangePickup(Handle, PickupChange.AngularVelocity, spin.X, spin.Y, spin.Z);
    /// <summary>Nobody can pick up a locked one.</summary>
    public bool TrySetLocked(bool isLocked) => SlForgeGame.ChangePickup(Handle, PickupChange.Locked, isLocked ? 1 : 0);
    /// <summary>It changes how long picking up takes, not how the pickup falls.</summary>
    public bool TrySetWeight(float kilograms) => SlForgeGame.ChangePickup(Handle, PickupChange.Weight, kilograms);
    /// <summary>For ammo boxes.</summary>
    public bool TrySetAmmo(ushort rounds) => SlForgeGame.ChangePickup(Handle, PickupChange.Ammo, rounds);
    /// <summary>For firearms. The server makes the code valid first.</summary>
    public bool TrySetAttachments(uint code) => SlForgeGame.ChangePickupAttachments(Handle, code);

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
    public static bool TrySpawn(ItemTypeId type, Vector3 position, Quaternion rotation, out Pickup pickup) =>
        TrySpawn(type, position, rotation, Vector3.One, out pickup);

    /// <summary>One in another size, which it keeps. It still falls like one of the usual size.</summary>
    public static bool TrySpawn(ItemTypeId type, Vector3 position, Quaternion rotation, Vector3 scale, out Pickup pickup)
    {
        bool ok = SlForgeGame.SpawnPickup(type, position, rotation, scale, out var obj);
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
