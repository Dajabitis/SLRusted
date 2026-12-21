using SLForge.SDK.Features.Items;
using SLForge.SDK.Native;

namespace SLForge.SDK.World;

/// <summary>
/// Read-only facility lists from one owner callback. Lists are consecutive reads, not an
/// atomic world snapshot. Each nonempty list uses the existing native probe and copy.
/// Captured lookups do not query the host or establish that an entity is still live.
/// </summary>
public sealed class MapSnapshot
{
    internal MapSnapshot(IReadOnlyList<Room> rooms, IReadOnlyList<Door> doors, IReadOnlyList<Pickup> pickups)
    {
        Rooms = rooms;
        Doors = doors;
        Pickups = pickups;
    }

    /// <summary>
    /// Captures the facility using the optional gameplay provider in the current owner callback.
    /// A host without that provider cannot capture a map.
    /// </summary>
    public static MapSnapshot Capture()
    {
        var rooms = Map.Rooms;
        if (rooms.Count != 0)
        {
            ulong worldId = rooms[0].WorldId;
            foreach (var room in rooms)
                if (worldId == 0 || room.WorldId != worldId)
                    throw GameInterop.InvalidResult();
        }
        return new(rooms, Map.Doors, Map.Pickups);
    }

    public IReadOnlyList<Room> Rooms { get; }
    public IReadOnlyList<Door> Doors { get; }
    public IReadOnlyList<Pickup> Pickups { get; }

    /// <summary>Finds a captured room by world epoch and index.</summary>
    public bool TryGetRoom(ulong worldId, uint index, out Room room)
    {
        if (worldId != 0)
            foreach (var candidate in Rooms)
                if (candidate.WorldId == worldId && candidate.Index == index)
                {
                    room = candidate;
                    return true;
                }
        room = default;
        return false;
    }

    /// <summary>Finds a captured door by network handle generation and component index.</summary>
    public bool TryGetDoor(EntityHandle handle, uint componentIndex, out Door door)
    {
        if (handle.IsAssigned)
            foreach (var candidate in Doors)
                if (candidate.Handle == handle && candidate.ComponentIndex == componentIndex)
                {
                    door = candidate;
                    return true;
                }
        door = default;
        return false;
    }

    /// <summary>Finds a captured pickup by network handle and generation.</summary>
    public bool TryGetPickup(EntityHandle handle, out Pickup pickup)
    {
        if (handle.IsAssigned)
            foreach (var candidate in Pickups)
                if (candidate.Handle == handle)
                {
                    pickup = candidate;
                    return true;
                }
        pickup = default;
        return false;
    }

    /// <summary>Uses the capture's association for a member door, not the caller's older fields.</summary>
    public bool TryGetRoom(Door door, out Room room)
    {
        room = default;
        if (!TryGetDoor(door.Handle, door.ComponentIndex, out var captured)
            || captured.RoomIndex is not int index || index < 0)
            return false;
        foreach (var candidate in Rooms)
            if (candidate.Index == (uint)index)
            {
                room = candidate;
                return true;
            }
        return false;
    }

    /// <summary>False for a room from outside this capture; an empty list is valid for a member room.</summary>
    public bool TryGetDoors(Room room, out IReadOnlyList<Door> matches)
    {
        matches = Array.Empty<Door>();
        if (!TryGetRoom(room.WorldId, room.Index, out var captured))
            return false;

        List<Door>? found = null;
        foreach (var door in Doors)
            if (door.RoomIndex is int index && index >= 0 && (uint)index == captured.Index)
                (found ??= []).Add(door);
        if (found is not null)
            matches = found.AsReadOnly();
        return true;
    }

    /// <summary>Returns the captured door components of a member room.</summary>
    public IReadOnlyList<Door> GetDoors(Room room) => TryGetDoors(room, out var matches) ? matches
        : throw new GameEntityUnavailableException($"Room {room.Index} of world {room.WorldId} is not in this map snapshot");
}
