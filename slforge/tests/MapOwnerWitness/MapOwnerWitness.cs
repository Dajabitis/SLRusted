using System.Text;
using System.Text.Json;
using SLForge.SDK;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

public sealed class MapOwnerWitness : Plugin
{
    private readonly string generation = Guid.NewGuid().ToString("N");
    private MapSnapshot? before;
    private int restarts;
    private int captures;

    public override void OnEnabled()
    {
        Write("enable", null, false);
        Events.Server.RoundRestarted(_ =>
        {
            Require(++restarts == 1 && captures == 1, "unexpected restart or no initial capture");
            Require(TryPostToOwner(() => Capture(afterRestart: true)), "restart owner capture was not queued");
        });
        Require(TryPostToOwner(() => Capture(afterRestart: false)), "initial owner capture was not queued");
    }

    private void Capture(bool afterRestart)
    {
        Require(SlForgeGame.HasGameplayApiV1, "Named never bound GameplayApiV1");
        MapSnapshot snapshot = Map.Capture();
        Require(snapshot.Rooms.Count > 0 && snapshot.Doors.Count > 0, "native facility is not ready");
        var room = snapshot.Rooms[0];
        Require(room.WorldId != 0 && snapshot.TryGetRoom(room.WorldId, room.Index, out var found) && found == room,
            "room generation could not be resolved");
        int linked = 0;
        var doors = new HashSet<(uint NetId, uint Generation, uint Component)>();
        foreach (Door door in snapshot.Doors)
        {
            Require(door.NetId != 0 && door.Handle.IsAssigned &&
                doors.Add((door.NetId, door.Handle.Generation, door.ComponentIndex)),
                "duplicate or invalid native door identity");
            Require(snapshot.TryGetDoor(door.Handle, door.ComponentIndex, out var matched) && matched == door,
                "door identity lookup failed");
            if (!snapshot.TryGetRoom(door, out var doorRoom)) continue;
            Require(doorRoom.WorldId == room.WorldId && door.RoomIndex is int index && index >= 0 &&
                doorRoom.Index == (uint)index && snapshot.GetDoors(doorRoom).Contains(door),
                "captured association was not reciprocal");
            linked++;
        }
        foreach (var pickup in snapshot.Pickups)
            Require(pickup.NetId != 0 && pickup.Handle.IsAssigned &&
                snapshot.TryGetPickup(pickup.Handle, out var foundPickup) && foundPickup == pickup,
                "native pickup failed handle lookup");
        Require(linked > 0, "no real door/room association observed");
        captures++;
        bool reusedDoorId = false;
        if (afterRestart)
        {
            var old = before ?? throw new InvalidOperationException("initial snapshot missing");
            var oldRoom = old.Rooms[0];
            Require(captures == 2 && restarts == 1 && oldRoom.WorldId != room.WorldId &&
                !snapshot.TryGetDoors(oldRoom, out _) &&
                old.TryGetRoom(oldRoom.WorldId, oldRoom.Index, out var oldFound) && oldFound == oldRoom,
                "old room epoch accepted by new capture or old snapshot changed");
            var byPair = snapshot.Doors.ToLookup(d => (d.NetId, d.ComponentIndex));
            foreach (Door oldDoor in old.Doors)
            {
                Require(!snapshot.TryGetDoor(oldDoor.Handle, oldDoor.ComponentIndex, out _) &&
                    !snapshot.TryGetRoom(oldDoor, out _),
                    "retired door accepted by the replacement snapshot");
                foreach (Door replacement in byPair[(oldDoor.NetId, oldDoor.ComponentIndex)])
                {
                    Require(replacement.Handle.Generation != oldDoor.Handle.Generation, "door generation reused across worlds");
                    reusedDoorId = true;
                }
            }
            before = null;
        }
        else
        {
            Require(captures == 1 && restarts == 0, "initial capture occurred twice or after restart");
            before = snapshot;
        }
        Write(afterRestart ? "after" : "before", snapshot, reusedDoorId, linked);
    }

    public override void OnDisabled()
    {
        before = null;
        Write("disable", null, false);
    }

    private void Write(string stage, MapSnapshot? snapshot, bool reusedDoorId, int linked = 0)
    {
        using var buffer = new MemoryStream();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("stage", stage);
            json.WriteString("plugin", Id);
            json.WriteString("generation", generation);
            json.WriteString("assembly", typeof(Map).Assembly.Location);
            json.WriteBoolean("gameplay", SlForgeGame.HasGameplayApiV1);
            json.WriteNumber("restarts", restarts);
            json.WriteNumber("captures", captures);
            if (snapshot is not null)
            {
                json.WriteNumber("world", snapshot.Rooms[0].WorldId);
                json.WriteNumber("rooms", snapshot.Rooms.Count);
                json.WriteNumber("doors", snapshot.Doors.Count);
                json.WriteNumber("pickups", snapshot.Pickups.Count);
                json.WriteNumber("linked", linked);
                json.WriteBoolean("reusedDoorId", reusedDoorId);
            }
            json.WriteEndObject();
        }
        Console.WriteLine("SLFORGE_MAP_OWNER:" + Encoding.UTF8.GetString(buffer.GetBuffer(), 0, (int)buffer.Length));
    }

    private static void Require(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException("Map owner witness: " + message);
    }
}
