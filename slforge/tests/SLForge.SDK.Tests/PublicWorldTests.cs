using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    static void PublicWorldTests()
    {
        Check(Server.TryBroadcast("shift", 3) && lastBroadcastText == "shift" && lastBroadcastDuration == 3,
            "server broadcast uses the existing host");
        var room = Map.Rooms.Single();
        var door = Map.Doors.Single();
        Check(Map.Pickups.Single().Type == ItemTypeId.Medkit, "Map exposes real pickup snapshots");
        Check(door.HasRoom && door.Room == room && room.Doors.Single() == door,
            "room and door navigation agree within the current world");

        var wrongComponent = new Door(door.Snapshot with { ComponentIndex = 99 });
        var recycled = new Door(door.Snapshot with { Handle = new EntityHandle(door.NetId, door.Handle.Generation + 1) });
        Check(!wrongComponent.TryGetRoom(out _) && recycled.Room is null,
            "a stale door component or generation must not borrow a new room");
        Check(new Door(door.Snapshot with { RoomIndex = 99 }).Room == room,
            "door navigation refreshes the room association instead of trusting an old index");

        roomWorld++;
        try
        {
            Check(!room.TryGetDoors(out var absent) && absent.Count == 0, "stale room has no current doors");
            Expect<GameEntityUnavailableException>(() => _ = room.Doors);
            Check(Map.Rooms.Single().Doors.Single() == door, "room index reuse works for the new world");
        }
        finally { roomWorld--; }

        var plugin = new CountingPlugin();
        int calls = 0;
        Expect<ArgumentException>(() => plugin.Commands.RegisterAdmin("bad", default, _ => null));
        Check(!plugin.TryGetCommandPermission("bad", out _), "default permission cannot create a public command");
        var token = plugin.Commands.RegisterAdmin("rp-notice", AdminPermission.Broadcasting,
            cmd => { calls++; return string.Join(" ", cmd.Args); }, "rp-msg");
        Check(plugin.TryGetCommandPermission("RP-NOTICE", out var required) && required == "Broadcasting"
            && plugin.TryGetCommandPermission("rp-msg", out var alias) && alias == required && calls == 0,
            "admin registration binds aliases and queries without running the handler");
        var ctx = new PluginCommandContext("RP-MSG", ["Shift", "A"], CommandSenderKind.ServerConsole,
            null, 0, ulong.MaxValue);
        Check(plugin.TryDispatchCommand(ctx, out var answer) && answer == "Shift A" && calls == 1,
            "post-authorization dispatch forwards split arguments once");
        token.Dispose();
        Check(!plugin.TryGetCommandPermission("rp-msg", out _) && !plugin.TryDispatchCommand(ctx, out _),
            "disposing admin registration retires every alias");
    }
}
