using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>Captured room observation. Room and zone IDs are the raw 15.0 schema identifiers.</summary>
public readonly record struct RoomSnapshot(ulong WorldId, uint Index, int RoomNameId, int ZoneId,
    Vector3 Position, bool HasLight)
{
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
    public Vector3 Position => snapshot.Position;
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
