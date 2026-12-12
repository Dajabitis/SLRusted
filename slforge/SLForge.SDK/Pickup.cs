using System.Numerics;

namespace SLForge.SDK;

/// <summary>Authoritative pickup observation; no persistent item handle or client-only object.</summary>
public readonly record struct PickupSnapshot(EntityHandle Handle, ItemTypeId Type, ushort Serial,
    Vector3 Position, Quaternion Rotation, bool IsLocked, ushort? SavedAmmo)
{
    public uint NetId => Handle.Id;
    internal static PickupSnapshot From(PickupStateNativeV1 raw) => new(raw.Handle, (ItemTypeId)raw.ItemType,
        checked((ushort)raw.Serial), new(raw.PositionX, raw.PositionY, raw.PositionZ),
        new(raw.RotationX, raw.RotationY, raw.RotationZ, raw.RotationW), raw.Locked != 0,
        raw.SavedAmmo < 0 ? null : checked((ushort)raw.SavedAmmo));
}

public static class Pickups
{
    public static IReadOnlyList<PickupSnapshot> List => SlForgeGame.ReadPickups();
    public static bool TrySpawn(ItemTypeId type,Vector3 position,Quaternion rotation,out GameObject obj)
        => SlForgeGame.SpawnPickup(type,position,rotation,out obj);
    public static bool TryDestroy(PickupSnapshot pickup) => SlForgeGame.DestroyPickup(pickup.Handle);
    public static bool TryDestroy(GameObject pickup) => SlForgeGame.DestroyPickup(pickup.Handle);
}
