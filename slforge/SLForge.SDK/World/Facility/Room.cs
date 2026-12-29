using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>The recognized PB1 facility zone identifiers.</summary>
public enum FacilityZone
{
    None = 0,
    LightContainment = 1,
    HeavyContainment = 2,
    Entrance = 3,
    Surface = 4,
    Other = 5,
}

/// <summary>Captured room observation. Room and zone IDs are the raw 15.0 schema identifiers.</summary>
public readonly record struct RoomSnapshot(ulong WorldId, uint Index, int RoomNameId, int ZoneId,
    Vector3 Position, bool HasLight)
{
    /// <summary>
    /// The recognized zone of this captured observation, or null for an absent
    /// snapshot or an unknown identifier. None (0) is a valid observed zone.
    /// This does not check whether the room still exists.
    /// </summary>
    public FacilityZone? KnownZone
    {
        get
        {
            if (WorldId == 0) return null;
            return ZoneId switch
            {
                (int)FacilityZone.None => FacilityZone.None,
                (int)FacilityZone.LightContainment => FacilityZone.LightContainment,
                (int)FacilityZone.HeavyContainment => FacilityZone.HeavyContainment,
                (int)FacilityZone.Entrance => FacilityZone.Entrance,
                (int)FacilityZone.Surface => FacilityZone.Surface,
                (int)FacilityZone.Other => FacilityZone.Other,
                _ => null,
            };
        }
    }

    internal static RoomSnapshot From(RoomStateNative raw) => new(raw.WorldId, raw.Index, raw.Name, raw.Zone,
        new(raw.PositionX, raw.PositionY, raw.PositionZ), raw.HasLight != 0);
}

/// <summary>
/// One facility room in a map epoch: identity is (WorldId, Index) only. Captured
/// fields live in <see cref="Snapshot"/>; mutations re-check the world ID on the host.
/// </summary>
public readonly struct Room : IEquatable<Room>
{
    readonly RoomSnapshot snapshot;
    internal Room(RoomSnapshot snapshot) => this.snapshot = snapshot;

    public RoomSnapshot Snapshot => snapshot;
    public ulong WorldId => snapshot.WorldId;
    public uint Index => snapshot.Index;
    public int RoomNameId => snapshot.RoomNameId;
    public int ZoneId => snapshot.ZoneId;
    /// <summary>The recognized zone of the captured snapshot, not a live query.</summary>
    public FacilityZone? KnownZone => snapshot.KnownZone;
    public Vector3 Position => snapshot.Position;
    /// <summary>How the room is turned in the world.</summary>
    public bool TryGetRotation(out Quaternion rotation) => SlForgeGame.TryRoomRotation(WorldId, Index, out rotation);
    public bool HasLight => snapshot.HasLight;
    public bool IsAssigned => WorldId != 0;

    /// <summary>Current components assigned to this room. A room from a retired map is unavailable.</summary>
    public IReadOnlyList<Door> Doors => TryGetDoors(out var doors) ? doors
        : throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");

    /// <summary>False for a stale room; true and an empty collection for a live room without doors.</summary>
    public bool TryGetDoors(out IReadOnlyList<Door> doors)
    {
        if (!IsAssigned || !Exists)
        {
            doors = Array.Empty<Door>();
            return false;
        }
        var matches = new List<Door>();
        foreach (var door in Map.Doors)
            if (door.RoomIndex == Index) matches.Add(door);
        doors = matches.AsReadOnly();
        return true;
    }

    public bool Exists => TryRefresh(out _);

    public bool TryRefresh(out Room fresh)
    {
        foreach (var candidate in Facility.Rooms)
        {
            if (candidate.WorldId == WorldId && candidate.Index == Index)
            {
                fresh = candidate;
                return true;
            }
        }
        fresh = default;
        return false;
    }

    public Room Refresh() => TryRefresh(out var fresh) ? fresh
        : throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");

    public bool TrySetLightColor(Vector4 color) => SlForgeGame.SetRoomColor(snapshot, color);

    public void SetLightColor(Vector4 color)
    {
        if (!TrySetLightColor(color))
            throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");
    }

    /// <summary>Gravity of the room, `Movement.DefaultGravity` unless changed.</summary>
    public bool TryGetGravity(out Vector3 gravity) => SlForgeGame.TryRoomGravity(WorldId, Index, out gravity);

    /// <summary>
    /// Everyone in the room gets this gravity, and their own back when they leave. It lasts until
    /// <see cref="TryResetGravity"/> or the next map. Thrown items keep the usual gravity.
    /// </summary>
    public bool TrySetGravity(Vector3 gravity) => SlForgeGame.SetRoomGravity(WorldId, Index, gravity);
    public void SetGravity(Vector3 gravity)
    {
        if (!TrySetGravity(gravity))
            throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");
    }
    public bool TryResetGravity() => SlForgeGame.SetRoomGravity(WorldId, Index, null);

    /// <summary>Returns the number of affected room lights; zero is a valid result.</summary>
    public bool TryBlackout(float seconds, out uint lights) => SlForgeGame.Blackout(snapshot, seconds, out lights);

    public uint Blackout(float seconds)
    {
        if (!TryBlackout(seconds, out var lights))
            throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");
        return lights;
    }

    public bool Equals(Room other) => WorldId == other.WorldId && Index == other.Index;
    public override bool Equals(object? obj) => obj is Room other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(WorldId, Index);
    public static bool operator ==(Room left, Room right) => left.Equals(right);
    public static bool operator !=(Room left, Room right) => !left.Equals(right);
    public override string ToString() => $"Room {Index} of world {WorldId}";
}

public static class Facility
{
    public static IReadOnlyList<Room> Rooms => SlForgeGame.ReadRooms();

    public static bool TryGetRoom(Player player, out Room room) => SlForgeGame.TryCurrentRoom(player.Handle, out room);

    public static Room GetRoom(Player player) =>
        TryGetRoom(player, out var room) ? room
        : throw new GameEntityUnavailableException($"Player {player.PlayerId} is not in a resolvable room");

    /// <summary>Forces every generator into the engaged state (SCP-079 recontainer semantics).</summary>
    public static bool TryEngageAllGenerators() => SlForgeGame.EngageAllGenerators();
}
