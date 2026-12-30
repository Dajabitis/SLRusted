using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>Captured door component state. TargetOpen is the commanded state, not the animation pose.</summary>
public readonly record struct DoorSnapshot(EntityHandle Handle, uint ComponentIndex, int? RoomIndex,
    bool TargetOpen, uint Locks, bool CardRequired, bool IsDamageable, Vector3 Position)
{
    public uint NetId => Handle.Id;
    public DoorLockReason ActiveLocks => (DoorLockReason)Locks;
    internal static DoorSnapshot From(DoorStateNative raw) => new(raw.Handle, raw.Component,
        raw.Room < 0 ? null : raw.Room, raw.Open != 0, raw.Locks, raw.CardRequired != 0,
        raw.Damageable != 0, new(raw.PositionX, raw.PositionY, raw.PositionZ));
}

public enum DoorKind { Other, Basic, Breakable, Pryable, Checkpoint, Elevator }

/// <param name="Permissions">0 when anybody may use it.</param>
/// <param name="RequiresAll">Whether one of the permissions is not enough.</param>
/// <param name="AnimationCooldown">Seconds until it can be used again.</param>
/// <param name="OpenLoopTime">How long a checkpoint stays open before its warning.</param>
/// <param name="WarningTime">How long a checkpoint warns before it closes.</param>
public readonly record struct DoorDetails(DoorKind Kind, ushort Permissions, bool RequiresAll, bool IsMoving,
    float AnimationCooldown, float OpenLoopTime, float WarningTime);

/// <summary>
/// One door component: network handle plus component index. Identity equality uses
/// only that pair; the captured fields come from <see cref="Snapshot"/> and go stale
/// when other code changes the door — re-read them with <see cref="TryRefresh"/>.
/// </summary>
public readonly struct Door : IEquatable<Door>
{
    readonly DoorSnapshot snapshot;
    internal Door(DoorSnapshot snapshot) => this.snapshot = snapshot;

    public DoorSnapshot Snapshot => snapshot;
    public EntityHandle Handle => snapshot.Handle;
    public uint ComponentIndex => snapshot.ComponentIndex;
    public int? RoomIndex => snapshot.RoomIndex;
    /// <summary>Whether the captured door had a room; this does not query the host.</summary>
    public bool HasRoom => RoomIndex.HasValue;
    /// <summary>Live room of this component, or null if the door or association is gone.</summary>
    public Room? Room => TryGetRoom(out var room) ? room : null;
    public bool TargetOpen => snapshot.TargetOpen;
    public uint Locks => snapshot.Locks;
    public DoorLockReason ActiveLocks => snapshot.ActiveLocks;
    public bool CardRequired => snapshot.CardRequired;
    public bool IsDamageable => snapshot.IsDamageable;
    public Vector3 Position => snapshot.Position;
    public uint NetId => snapshot.NetId;
    public bool IsAssigned => Handle.IsAssigned;

    public bool Exists => TryRefresh(out _);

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

    /// <summary>The room this component belongs to in the current epoch, if the host lists one.</summary>
    public bool TryGetRoom(out Room room)
    {
        // Indices can be reused after a map change. Re-resolve the exact component first.
        if (!IsAssigned || !TryRefresh(out var fresh) || fresh.RoomIndex is not int index)
        {
            room = default;
            return false;
        }
        foreach (var candidate in Facility.Rooms)
        {
            if (candidate.Index == index)
            {
                room = candidate;
                return true;
            }
        }
        room = default;
        return false;
    }

    /// <summary>Trusted server override like RA open/close, not a player interaction or permission check.</summary>
    public bool TrySetOpen(bool open) => SlForgeGame.SetDoorOpen(Handle, ComponentIndex, open);

    public void SetOpen(bool open)
    {
        if (!TrySetOpen(open))
            throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} is unavailable");
    }

    /// <summary>Sets or clears one lock bit. The host accepts <see cref="DoorLockReason.AdminCommand"/> and <see cref="DoorLockReason.Isolation"/> only.</summary>
    public bool TrySetLock(DoorLockReason reason, bool enabled) => SlForgeGame.SetDoorLock(snapshot, reason, enabled);

    public void SetLock(DoorLockReason reason, bool enabled)
    {
        if (!TrySetLock(reason, enabled))
            throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} is unavailable");
    }

    // Convenience for the admin-command lock bit, the common plugin case.
    public bool TrySetLocked(bool locked) => TrySetLock(DoorLockReason.AdminCommand, locked);

    public void SetLocked(bool locked) => SetLock(DoorLockReason.AdminCommand, locked);

    public bool HasLock(DoorLockReason reason) =>
        TryRefresh(out var fresh) && fresh.ActiveLocks.HasFlag(reason);

    /// <summary>The name Remote Admin knows the door by, such as <c>GATE_A</c>. Most doors have none.</summary>
    /// <summary>The direction the door faces.</summary>
    public bool TryGetForward(out Vector3 forward) => SlForgeGame.TryDoorForward(NetId, out forward);
    public bool TryGetName(out string name) => SlForgeGame.TryDoorTag(NetId, ComponentIndex, out name);
    public bool TryReadDetails(out DoorDetails details) => SlForgeGame.TryDoorDetails(NetId, ComponentIndex, out details);
    /// <summary>The sound and the lights of a card that does not fit.</summary>
    /// <param name="permissions">Those that the player has.</param>
    public bool TryPlayDenied(ushort permissions = 0) => SlForgeGame.DenyDoor(NetId, ComponentIndex, permissions);
    public bool TryRepair() => SlForgeGame.RepairDoor(snapshot);

    public void Repair()
    {
        if (!TryRepair())
            throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} cannot be repaired");
    }

    public bool TryReadAnimation(out DoorAnimationSnapshot state) => SlForgeGame.ReadDoorAnimation(snapshot, out state);

    public DoorAnimationSnapshot ReadAnimation() => TryReadAnimation(out var state) ? state
        : throw new GameEntityUnavailableException($"Door component {ComponentIndex} of object {Handle} is unavailable");

    public bool Equals(Door other) => Handle == other.Handle && ComponentIndex == other.ComponentIndex;
    public override bool Equals(object? obj) => obj is Door other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Handle, ComponentIndex);
    public static bool operator ==(Door left, Door right) => left.Equals(right);
    public static bool operator !=(Door left, Door right) => !left.Equals(right);
    public override string ToString() => $"Door {Handle} component {ComponentIndex}";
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
