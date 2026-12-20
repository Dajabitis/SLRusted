using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Items;
using SLForge.SDK.World;

internal static partial class Program
{
    private static bool includeForeignMapRoom;
    private static bool replaceCapturedDoor;

    static void MapSnapshotTests()
    {
        int beforeCapture = nativeCalls;
        var map = Map.Capture();
        Check(nativeCalls == beforeCapture + 6, "nonempty capture probes and copies each of the three buffers");
        Check(map.Rooms.Count == 1 && map.Doors.Count == 1 && map.Pickups.Count == 1,
            "map snapshot captures rooms, doors and pickups");
        var room = map.Rooms[0];
        var door = map.Doors[0];
        var pickup = map.Pickups[0];

        int beforeReads = nativeCalls;
        Check(map.TryGetRoom(room.WorldId, room.Index, out var capturedRoom) && capturedRoom == room,
            "snapshot finds its captured room by world and index");
        Check(!map.TryGetRoom(0, room.Index, out _) && !map.TryGetRoom(room.WorldId, 999, out _) &&
            !map.TryGetRoom(0, 0, out _),
            "snapshot room lookup rejects a missing world or index");
        Check(map.TryGetDoor(door.Handle, door.ComponentIndex, out var capturedDoor) && capturedDoor == door,
            "snapshot finds its captured door by handle and component");
        Check(!map.TryGetDoor(door.Handle, 99, out _) &&
            !map.TryGetDoor(new EntityHandle(door.NetId, door.Handle.Generation + 1), door.ComponentIndex, out _),
            "snapshot door lookup checks component and generation");
        Check(map.TryGetPickup(pickup.Handle, out var capturedPickup) && capturedPickup == pickup,
            "snapshot finds its captured pickup by handle");
        Check(!map.TryGetPickup(new EntityHandle(pickup.NetId, pickup.Handle.Generation + 1), out _),
            "snapshot pickup lookup checks generation");
        Check(map.TryGetRoom(door, out var roomOfDoor) && roomOfDoor == room,
            "captured door resolves its captured room without a host read");
        Check(map.TryGetDoors(room, out var roomDoors) && roomDoors.Count == 1 && roomDoors[0] == door,
            "captured room resolves its captured doors without a host read");
        Check(map.GetDoors(room).Single() == door && roomDoors is not Door[],
            "snapshot door navigation returns a read-only view");
        Check(nativeCalls == beforeReads, "map snapshot lookups make no host calls");

        var foreignRoom = new Room(room.Snapshot with { WorldId = room.WorldId + 1 });
        Check(!map.TryGetDoors(foreignRoom, out var noDoors) && noDoors.Count == 0,
            "foreign room is not accepted by snapshot door navigation");
        Expect<GameEntityUnavailableException>(() => _ = map.GetDoors(foreignRoom));
        Check(!map.TryGetDoors(default, out var defaultDoors) && defaultDoors.Count == 0,
            "default room is not part of a map snapshot");
        int beforeMembership = nativeCalls;
        var foreignDoor = new Door(door.Snapshot with
        {
            Handle = new EntityHandle(door.NetId, door.Handle.Generation + 1)
        });
        Check(!map.TryGetRoom(foreignDoor, out var foreignDoorRoom) && !foreignDoorRoom.IsAssigned &&
            !map.TryGetRoom(new Door(door.Snapshot with { ComponentIndex = 99 }), out _) &&
            !map.TryGetRoom(default(Door), out _),
            "snapshot rejects a recycled generation, other component, or default door even if its room index matches");
        Check(map.TryGetRoom(new Door(door.Snapshot with { RoomIndex = 99 }), out var capturedAssociation) &&
            capturedAssociation == room,
            "snapshot uses its own captured room association for a matching identity");
        Check(nativeCalls == beforeMembership, "snapshot membership checks make no host calls");

        Check(map.Rooms is not Room[] && map.Doors is not Door[] && map.Pickups is not Pickup[],
            "snapshot collections do not expose their backing arrays");
        Expect<NotSupportedException>(() => ((IList<Room>)map.Rooms).Add(default));
        Expect<NotSupportedException>(() => ((IList<Door>)map.Doors).Add(default));
        Expect<NotSupportedException>(() => ((IList<Pickup>)map.Pickups).Add(default));

        var recycledDoor = new Door(door.Snapshot with { Handle = new EntityHandle(door.NetId, door.Handle.Generation + 1) });
        int beforeDefault = nativeCalls;
        Check(!default(Door).TryGetRoom(out var defaultRoom) && !defaultRoom.IsAssigned &&
            nativeCalls == beforeDefault, "default door rejects before either host list read");
        int beforeRecycled = nativeCalls;
        Check(!recycledDoor.TryGetRoom(out var recycledRoom) && !recycledRoom.IsAssigned &&
            nativeCalls == beforeRecycled + 2, "recycled door refreshes only the door buffer, not the room buffer");
        int beforeLive = nativeCalls;
        Check(door.TryGetRoom(out var liveRoom) && liveRoom == room && nativeCalls == beforeLive + 4,
            "live door probes and copies both buffers");

        includeForeignMapRoom = true;
        try
        {
            int beforeMixed = nativeCalls;
            Expect<GameApiCallException>(() => _ = Map.Capture());
            Check(nativeCalls == beforeMixed + 2, "capture rejects mixed room epochs before reading doors or pickups");
        }
        finally
        {
            includeForeignMapRoom = false;
        }

        // A capture stays self-consistent when a new map epoch starts.
        ulong oldWorld = roomWorld;
        try
        {
            roomWorld++;
            replaceCapturedDoor = true;
            var next = Map.Capture();
            Check(next.TryGetRoom(roomWorld, room.Index, out var nextRoom) && nextRoom != room &&
                !next.TryGetRoom(oldWorld, room.Index, out _),
                "new map epoch capture carries a new room identity");
            Check(map.TryGetRoom(oldWorld, room.Index, out var oldRoom) && oldRoom == room &&
                map.GetDoors(oldRoom).Single() == door,
                "existing snapshot keeps its own room identity and doors after epoch change");
            Check(!next.TryGetDoors(room, out var staleDoors) && staleDoors.Count == 0,
                "old epoch room is foreign to the new snapshot");
            Check(next.TryGetDoors(nextRoom, out var nextDoors) && nextDoors.Count == 1 &&
                nextDoors[0] == next.Doors[0],
                "new snapshot navigates within its own epoch");
            int beforeCrossEpoch = nativeCalls;
            Check(!next.TryGetRoom(door, out _) &&
                next.TryGetRoom(next.Doors[0], out var association) && association == nextRoom &&
                nativeCalls == beforeCrossEpoch,
                "same net id and component in a new generation does not associate an old-world door");
        }
        finally
        {
            replaceCapturedDoor = false;
            roomWorld = oldWorld;
        }
    }
}
