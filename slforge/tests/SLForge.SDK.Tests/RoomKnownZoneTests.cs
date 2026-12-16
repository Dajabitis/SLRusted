using SLForge.SDK;
using SLForge.SDK.Native;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    static void RoomKnownZoneTests()
    {
        Check(default(RoomSnapshot).ZoneId == 0 && default(RoomSnapshot).KnownZone is null &&
            default(Room).KnownZone is null, "an absent snapshot is not a room in zone None");

        var unassigned = RoomSnapshot.From(new RoomStateNative { Zone = 4 });
        Check(unassigned.ZoneId == 4 && unassigned.KnownZone is null,
            "a valid-looking raw zone does not assign an empty world");

        FacilityZone[] known =
        {
            FacilityZone.None, FacilityZone.LightContainment, FacilityZone.HeavyContainment,
            FacilityZone.Entrance, FacilityZone.Surface, FacilityZone.Other,
        };
        for (int id = 0; id < known.Length; id++)
        {
            var snapshot = RoomSnapshot.From(new RoomStateNative { WorldId = 17, Index = 0, Zone = id });
            var room = new Room(snapshot);
            Check(snapshot.ZoneId == id && snapshot.KnownZone == known[id] &&
                room.ZoneId == id && room.KnownZone == known[id],
                $"PB1 zone {id} maps exactly without changing the raw identifier");
        }

        foreach (int id in new[] { -1, 6, 256 })
        {
            var snapshot = RoomSnapshot.From(new RoomStateNative { WorldId = 17, Index = 0, Zone = id });
            var room = new Room(snapshot);
            Check(snapshot.ZoneId == id && snapshot.KnownZone is null &&
                room.ZoneId == id && room.KnownZone is null,
                $"unknown zone {id} remains raw rather than becoming a known zone");
        }
    }
}
