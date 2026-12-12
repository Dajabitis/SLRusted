using System.Numerics;

namespace SLForge.SDK;

/// <summary>Door component snapshot. TargetOpen is the commanded state, not the current animation pose.</summary>
public readonly record struct DoorSnapshot(EntityHandle Handle, uint ComponentIndex, int? RoomIndex,
    bool TargetOpen, uint Locks, bool CardRequired, bool IsDamageable, Vector3 Position)
{
    public uint NetId => Handle.Id;
    public DoorLockReason ActiveLocks => (DoorLockReason)Locks;
    internal static DoorSnapshot From(DoorStateNativeV1 raw) => new(raw.Handle, raw.Component,
        raw.Room < 0 ? null : raw.Room, raw.Open != 0, raw.Locks, raw.CardRequired != 0,
        raw.Damageable != 0, new(raw.PositionX, raw.PositionY, raw.PositionZ));
}

public static class Doors
{
    public static IReadOnlyList<DoorSnapshot> List => SlForgeGame.ReadDoors();
    // Only the admin lock bit is writable through this API; other bits are observable.
    public static bool TrySetLocked(DoorSnapshot door,bool locked) => SlForgeGame.SetDoorLock(door,DoorLockReason.AdminCommand,locked);
    public static bool TryRepair(DoorSnapshot door) => SlForgeGame.RepairDoor(door);
    public static bool TryReadAnimation(DoorSnapshot door,out DoorAnimationSnapshot state) => SlForgeGame.ReadDoorAnimation(door,out state);
    /// <summary>Trusted server override like RA open/close, not a player interaction or permission check.</summary>
    public static bool TrySetOpen(DoorSnapshot door, bool open) => SlForgeGame.SetDoorOpen(door.Handle, door.ComponentIndex, open);
}
