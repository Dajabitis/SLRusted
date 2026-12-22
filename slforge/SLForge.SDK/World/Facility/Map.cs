using System.Numerics;
using DoorCatalog = SLForge.SDK.World.Doors;
using PickupCatalog = SLForge.SDK.Features.Items.Pickups;

namespace SLForge.SDK.World;

/// <summary>
/// Current facility on the owner thread. Each collection is a fresh, read-only snapshot;
/// save it locally if you need more than one pass. No subscriptions or per-tick cache.
/// </summary>
public static class Map
{
    public static IReadOnlyList<Door> Doors => DoorCatalog.List;
    public static IReadOnlyList<Room> Rooms => Facility.Rooms;
    public static IReadOnlyList<Pickup> Pickups => PickupCatalog.List;

    /// <summary>Captures the three facility lists through the optional gameplay provider.</summary>
    public static MapSnapshot Capture() => MapSnapshot.Capture();

    /// <summary>Spawns a server-owned pickup. Omitted rotation means upright, not a zero quaternion.</summary>
    public static Pickup SpawnPickup(ItemTypeId type, Vector3 position, Quaternion? rotation = null) =>
        PickupCatalog.Spawn(type, position, rotation ?? Quaternion.Identity);

    public static bool TrySpawnPickup(ItemTypeId type, Vector3 position, out Pickup pickup,
        Quaternion? rotation = null) =>
        PickupCatalog.TrySpawn(type, position, rotation ?? Quaternion.Identity, out pickup);
}
