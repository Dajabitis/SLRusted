using System.Numerics;

namespace SLForge.SDK;

/// <summary>
/// One door component: the network object handle plus the component index inside it.
/// The remaining fields are a captured observation; re-read with <see cref="TryRefresh"/>
/// after other code may have changed the door. TargetOpen is the commanded state, not
/// the current animation pose.
/// </summary>
public readonly record struct Door(EntityHandle Handle, uint ComponentIndex, int? RoomIndex,
    bool TargetOpen, uint Locks, bool CardRequired, bool IsDamageable, Vector3 Position)
{
    public uint NetId => Handle.Id;
    public DoorLockReason ActiveLocks => (DoorLockReason)Locks;

    internal static Door From(DoorStateNativeV1 raw) => new(raw.Handle, raw.Component,
        raw.Room < 0 ? null : raw.Room, raw.Open != 0, raw.Locks, raw.CardRequired != 0,
        raw.Damageable != 0, new(raw.PositionX, raw.PositionY, raw.PositionZ));

    /// <summary>True while the same handle and component are still reported by the host.</summary>
    public bool Exists => TryRefresh(out _);

    /// <summary>Re-reads this component from the authoritative door list.</summary>
    public bool TryRefresh(out Door fresh)
    {
        foreach (var candidate in Doors.List)
        {
            if (candidate.Handle == Handle && candidate.ComponentIndex == ComponentIndex)
            {
                fresh = candidate;
                return true;
            }
        }
        fresh = default;
        return false;
    }

    public Door Refresh() => TryRefresh(out var fresh) ? fresh
        : throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} is unavailable");

    /// <summary>Trusted server override like RA open/close, not a player interaction or permission check.</summary>
    public bool TrySetOpen(bool open) => SlForgeGame.SetDoorOpen(Handle, ComponentIndex, open);

    public void SetOpen(bool open)
    {
        if (!TrySetOpen(open))
            throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} is unavailable");
    }

    // Only the admin lock bit is writable through this API; other bits are observable.
    public bool TrySetLocked(bool locked) => SlForgeGame.SetDoorLock(this, DoorLockReason.AdminCommand, locked);

    public void SetLocked(bool locked)
    {
        if (!TrySetLocked(locked))
            throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} is unavailable");
    }

    public bool TryRepair() => SlForgeGame.RepairDoor(this);

    public void Repair()
    {
        if (!TryRepair())
            throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} cannot be repaired");
    }

    public bool TryReadAnimation(out DoorAnimationSnapshot state) => SlForgeGame.ReadDoorAnimation(this, out state);

    public DoorAnimationSnapshot ReadAnimation() => TryReadAnimation(out var state) ? state
        : throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} is unavailable");
}

public static class Doors
{
    /// <summary>All door components reported by the host at call time.</summary>
    public static IReadOnlyList<Door> List => SlForgeGame.ReadDoors();

    public static bool TryGet(EntityHandle handle, uint componentIndex, out Door door)
    {
        foreach (var candidate in List)
        {
            if (candidate.Handle == handle && candidate.ComponentIndex == componentIndex)
            {
                door = candidate;
                return true;
            }
        }
        door = default;
        return false;
    }

    public static Door Get(EntityHandle handle, uint componentIndex) =>
        TryGet(handle, componentIndex, out var door) ? door
        : throw new GameEntityUnavailableException($"Door component {componentIndex} of object {handle} is unavailable");
}
