using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using WorldEnvironment = SLForge.SDK.World.Environment;
using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    static int lastPrimShape = -1;
    static int lastPrimFlags = -1;
    static EntityHandle lastPrivPlayer;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubAttachments(IntPtr c, EntityHandle h, uint a, ulong generation, uint b, uint* o) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubDoorLock(IntPtr c, EntityHandle h, uint comp, uint reason, int on) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubDoorRepair(IntPtr c, EntityHandle h, uint comp) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubDoorAnimation(IntPtr c, EntityHandle h, uint comp, float* a, float* b, int* d) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubRoomColor(IntPtr c, ulong w, uint i, float* v) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubPickupSpawn(IntPtr c, int t, PoseNative* p, EntityHandle* o) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubPickupDestroy(IntPtr c, EntityHandle h) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubToyTransform(IntPtr c, EntityHandle h, PoseNative* p) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubToyDestroy(IntPtr c, EntityHandle h) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubToyColor(IntPtr c, EntityHandle h, float* v) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WStubToyText(IntPtr c, EntityHandle h, byte* p, int len) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WPrimitiveSpawn(IntPtr c, PrimitiveNative* v, EntityHandle* o)
    {
        lastPrimShape = v->Shape;
        lastPrimFlags = (int)v->Flags;
        *o = new EntityHandle(500, 1);
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WPrivateSpawn(IntPtr c, EntityHandle player, PrimitiveNative* v, PrivateVisualNative* o)
    {
        lastPrivPlayer = player;
        *o = new PrivateVisualNative { WorldId = 7, NetId = 501, RecipientNetId = NetId };
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WPrivateUpdate(IntPtr c, PrivateVisualNative id, PoseNative* p, float* v) => 0;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WPrivateDestroy(IntPtr c, PrivateVisualNative id) => 0;

    static int pickupCapabilitySpawnCalls, pickupCapabilitySpawnResult;
    static EntityHandle pickupCapabilityHandle;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WPickupSpawnCapability(IntPtr c, int t, PoseNative* p, EntityHandle* o)
    {
        int status = Status();
        if (status != 0) return status;
        pickupCapabilitySpawnCalls++;
        if (pickupCapabilitySpawnResult != 0) return pickupCapabilitySpawnResult;
        *o = pickupCapabilityHandle;
        return 0;
    }

    static int primitiveCapabilitySpawnCalls, primitiveCapabilitySpawnResult;
    static EntityHandle primitiveCapabilityHandle;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WPrimitiveSpawnCapability(IntPtr c, PrimitiveNative* p, EntityHandle* o)
    {
        int status = Status();
        if (status != 0) return status;
        primitiveCapabilitySpawnCalls++;
        if (primitiveCapabilitySpawnResult != 0) return primitiveCapabilitySpawnResult;
        *o = primitiveCapabilityHandle;
        return 0;
    }

    static void WorldSpawnCapabilityTests()
    {
        Check(!SlForgeGame.HasWorldApiV1 && !SlForgeGame.HasGameplayApiV1, "world spawn capabilities start absent");
        int beforeUnassigned = nativeCalls;
        Check(!default(Pickup).Exists && !default(Pickup).TryRefresh(out var unset) && !unset.IsAssigned &&
            !Pickups.TryGet(new EntityHandle(70, 0), out var invalid) && !invalid.IsAssigned && nativeCalls == beforeUnassigned,
            "unassigned pickup identity cannot query gameplay capability or native state");
        var table = WorldTable();
        table.PickupSpawn = &WPickupSpawnCapability;
        table.PrimitiveSpawn = &WPrimitiveSpawnCapability;
        SlForgeGame.SetWorldApi(table);
        var position = new Vector3(3, 4, 5);
        var rotation = Quaternion.Identity;
        var settings = new PrimitiveSettings(PrimitiveShape.Cube, new ObjectPose(position, rotation, new Vector3(3, 3, 3)),
            Vector4.One, PrimitiveFlags.Visible);
        pickupCapabilityHandle = new EntityHandle(70, 8);
        primitiveCapabilityHandle = new EntityHandle(100, 10);
        bool previousContext = contextReady;
        try
        {
            int before = nativeCalls;
            Check(Pickups.TrySpawn(ItemTypeId.Medkit, position, rotation, out var partial) &&
                partial.Handle == pickupCapabilityHandle && partial.Type == ItemTypeId.Medkit &&
                partial.Serial == 0 && partial.Position == position && partial.Rotation == rotation &&
                pickupCapabilitySpawnCalls == 1 && nativeCalls == before + 1,
                "world-only pickup spawn returns committed handle with unknown serial, no gameplay probe");

            pickupCapabilitySpawnResult = 2;
            Check(!Pickups.TrySpawn(ItemTypeId.Medkit, position, rotation, out var rejected) &&
                !rejected.IsAssigned && pickupCapabilitySpawnCalls == 2, "world-only native rejection stays false");
            pickupCapabilitySpawnResult = 0;
            before = nativeCalls;
            Check(!rejected.Exists && !rejected.TryRefresh(out var rejectedRefresh) && !rejectedRefresh.IsAssigned &&
                !Pickups.TryGet(rejected.Handle, out var rejectedLookup) && !rejectedLookup.IsAssigned && nativeCalls == before,
                "rejected world-only spawn returns an unassigned pickup that needs no gameplay observation");
            Expect<NotSupportedException>(() => _ = partial.Exists);
            Expect<NotSupportedException>(() => partial.TryRefresh(out _));
            Expect<NotSupportedException>(() => Pickups.TryGet(partial.Handle, out _));
            Check(nativeCalls == before, "assigned world-only pickup still requires gameplay capability");

            before = nativeCalls;
            Check(AdminToys.TrySpawnPrimitive(settings, out var partialToy) && partialToy.Handle == primitiveCapabilityHandle &&
                partialToy.Position == settings.Pose.Position && partialToy.Rotation == settings.Pose.Rotation &&
                partialToy.Scale == settings.Pose.Scale && primitiveCapabilitySpawnCalls == 1 && nativeCalls == before + 1,
                "world-only primitive spawn returns committed handle with requested pose, no gameplay probe");
            primitiveCapabilitySpawnResult = 2;
            Check(!AdminToys.TrySpawnPrimitive(settings, out var rejectedToy) && !rejectedToy.IsAssigned &&
                primitiveCapabilitySpawnCalls == 2, "world-only primitive rejection stays false");
            primitiveCapabilitySpawnResult = 0;

            SetGameplayTable();
            Check(Pickups.TrySpawn(ItemTypeId.Medkit, position, rotation, out var observed) &&
                observed.Handle == pickupCapabilityHandle && observed.Serial == 1 &&
                observed.Position == Vector3.Zero && pickupCapabilitySpawnCalls == 3,
                "both capabilities retain the fresh listed pickup observation");
            Check(observed.Exists && observed.TryRefresh(out var refreshed) && refreshed == observed && refreshed.Serial == 1 &&
                Pickups.TryGet(observed.Handle, out var found) && found == observed && found.Serial == 1,
                "assigned listed pickup lookup and refresh preserve live generational observations");
            Check(!Pickups.TryGet(new EntityHandle(observed.Handle.Id, observed.Handle.Generation + 1), out var stale) && !stale.IsAssigned,
                "stale pickup generation cannot resolve to a different live pickup");
            pickupCapabilityHandle = new EntityHandle(71, 8);
            Check(Pickups.TrySpawn(ItemTypeId.Medkit, position, rotation, out var pending) &&
                pending.Handle == pickupCapabilityHandle && pending.Serial == 0 &&
                pending.Position == position && pickupCapabilitySpawnCalls == 4,
                "both capabilities retain the fallback when the new handle is not listed");
            Check(!pending.Exists && !pending.TryRefresh(out var pendingRefresh) && !pendingRefresh.IsAssigned,
                "assigned but absent pickup stays unavailable rather than becoming the requested fallback");

            Check(AdminToys.TrySpawnPrimitive(settings, out var observedToy) && observedToy.Handle == primitiveCapabilityHandle &&
                observedToy.Position == Vector3.Zero && observedToy.Scale.X == 2 && primitiveCapabilitySpawnCalls == 3,
                "both capabilities retain the fresh listed primitive observation");
            primitiveCapabilityHandle = new EntityHandle(101, 10);
            Check(AdminToys.TrySpawnPrimitive(settings, out var pendingToy) && pendingToy.Handle == primitiveCapabilityHandle &&
                pendingToy.Position == settings.Pose.Position && pendingToy.Scale == settings.Pose.Scale &&
                primitiveCapabilitySpawnCalls == 4, "both capabilities retain the primitive pose fallback when not listed");

            contextReady = false;
            before = nativeCalls;
            Check(!default(Pickup).Exists && nativeCalls == before, "unassigned pickup cannot probe a rejected context");
            ExpectReason(GameApiUnavailableReason.ContextRejected, () => _ = observed.Exists);
            ExpectReason(GameApiUnavailableReason.ContextRejected, () => Pickups.TryGet(observed.Handle, out _));
            Check(nativeCalls == before + 2, "each assigned lookup observes the native context rejection once");
            ExpectReason(GameApiUnavailableReason.ContextRejected, () =>
                Pickups.TrySpawn(ItemTypeId.Medkit, position, rotation, out _));
            Check(pickupCapabilitySpawnCalls == 4, "rejected context cannot commit another pickup spawn");
            ExpectReason(GameApiUnavailableReason.ContextRejected, () => AdminToys.TrySpawnPrimitive(settings, out _));
            Check(primitiveCapabilitySpawnCalls == 4, "rejected context cannot commit another primitive spawn");
        }
        finally
        {
            contextReady = previousContext;
            SlForgeGame.ResetGameplayApi();
            SlForgeGame.ResetWorldApi();
            pickupCapabilityHandle = default;
            pickupCapabilitySpawnCalls = pickupCapabilitySpawnResult = 0;
            primitiveCapabilityHandle = default;
            primitiveCapabilitySpawnCalls = primitiveCapabilitySpawnResult = 0;
        }
    }

    static void SetWorldTable() => SlForgeGame.SetWorldApi(WorldTable());

    static WorldApiNative WorldTable() => new()
    {
        Attachments = &WStubAttachments, DoorLock = &WStubDoorLock, DoorRepair = &WStubDoorRepair,
        DoorAnimation = &WStubDoorAnimation, RoomColor = &WStubRoomColor,
        PickupSpawn = &WStubPickupSpawn, PickupDestroy = &WStubPickupDestroy,
        PrimitiveSpawn = &WPrimitiveSpawn, ToyTransform = &WStubToyTransform,
        ToyDestroy = &WStubToyDestroy, ToyColor = &WStubToyColor, ToyText = &WStubToyText,
        PrivateSpawn = &WPrivateSpawn, PrivateUpdate = &WPrivateUpdate,
        PrivateDestroy = &WPrivateDestroy,
    };

    static void ForcedFogReadTests(Player player)
    {
        byte previousIntensity = effectValue;
        bool wasPresent = playerPresent;
        try
        {
            effectValue = 0;
            Check(WorldEnvironment.TryReadForcedFog(player, out var mode) && mode is null &&
                !WorldEnvironment.TryGetFog(player, out var legacy) && legacy == FogType.None,
                "a readable clear override is distinct from an unavailable player");

            effectValue = 1;
            Check(WorldEnvironment.TryReadForcedFog(player, out mode) && mode == FogType.None &&
                WorldEnvironment.TryGetFog(player, out legacy) && legacy == FogType.None,
                "explicit None is a non-null override and legacy fog still reports it");

            effectValue = (byte)((byte)FogType.PocketDimension + 1);
            Check(WorldEnvironment.TryReadForcedFog(player, out mode) && mode == FogType.PocketDimension &&
                effectValue == (byte)FogType.PocketDimension + 1,
                "highest known FogControl intensity is read without changing the override");

            effectValue = (byte)((byte)FogType.PocketDimension + 2);
            Check(!WorldEnvironment.TryReadForcedFog(player, out mode) && mode is null &&
                !WorldEnvironment.TryGetFog(player, out _),
                "an unknown positive intensity is not a known or cleared override");

            playerPresent = false;
            effectValue = 1;
            Check(!WorldEnvironment.TryReadForcedFog(player, out mode) && mode is null &&
                !WorldEnvironment.TryGetFog(player, out _),
                "a stale player does not read as cleared or explicitly forced");
        }
        finally
        {
            effectValue = previousIntensity;
            playerPresent = wasPresent;
        }

        Exception? error = null;
        var worker = new Thread(() =>
        {
            try { WorldEnvironment.TryReadForcedFog(player, out _); }
            catch (Exception ex) { error = ex; }
        });
        worker.Start();
        worker.Join();
        Check(error is GameApiUnavailableException { Reason: GameApiUnavailableReason.WrongThread },
            "forced fog read still requires the owner thread");
    }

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

        // Custom-world facades over the mock host: fog intensity mapping, private
        // visual routing, and primitive-body spawn arguments.
        SetWorldTable();
        var player = Player.GetByConnectionId(ConnectionId);
        Check(WorldEnvironment.TrySetFog(player, FogType.ChristmasOutside) && effectValue == (byte)FogType.ChristmasOutside + 1,
            "fog writes FogControl intensity fog+1");
        Check(WorldEnvironment.TryGetFog(player, out var fog) && fog == FogType.ChristmasOutside,
            "fog round-trips through the effect intensity");
        Check(!WorldEnvironment.TrySetFog(player, (FogType)((byte)FogType.PocketDimension + 1)) && effectValue == (byte)FogType.ChristmasOutside + 1,
            "out-of-range fog rejected client-side");
        Check(WorldEnvironment.TryClearFog(player) && effectValue == 0 && !WorldEnvironment.TryGetFog(player, out _),
            "fog clear disables the effect");
        ForcedFogReadTests(player);
        Check(Visuals.TryCreatePrimitive(player, PrimitiveShape.Cube, ObjectPose.At(new Vector3(1, 2, 3)), new Vector4(1, 0, 0, 1), out var visual)
            && visual.NetId == 501 && lastPrivPlayer == player.Handle,
            "private visual routes to the recipient");
        Check(PhysicsBodies.TryCreateBox(new Vector3(0, 0, 5), Quaternion.Identity, new Vector3(2, 2, 2), out var body, PrimitiveFlags.Collidable)
            && body.NetId == 500 && lastPrimShape == (int)PrimitiveShape.Cube && lastPrimFlags == (int)PrimitiveFlags.Collidable,
            "physics box spawns a collidable cube primitive");
    }
}
