using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class Program
{
    private static void VerifyFeatureReadPrefixes()
    {
        Require(sizeof(Services) == 64 && sizeof(RosterRow) == 16 && sizeof(RoomRow) == 40
            && sizeof(DoorRow) == 44 && sizeof(PickupRow) == 52, "scoped list table/record sizes");
        Require(Offset(nameof(Services.ListPlayerRoster)) == 24 && Offset(nameof(Services.ListRooms)) == 32
            && Offset(nameof(Services.ListDoors)) == 40 && Offset(nameof(Services.ListPickups)) == 48
            && Offset(nameof(Services.ResolveCommandSender)) == 56,
            "scoped list prefix offsets");

        const nint token = 185;
        var owner = new object();
        var table = new Services {
            Bytes = 24, Major = Services.ContractMajor, ListPlayerRoster = &ProbeRoster,
            ListRooms = &ProbeRooms, ListDoors = &ProbeDoors, ListPickups = &ProbePickups
        };
        // Same address for every fixture but only Bytes from the producer header is admitted.
        foreach (uint prefix in new uint[] { 24, 32, 40, 48, 56 })
        {
            table.Bytes = prefix;
            var bound = new NativeGameServices(token, &table, (nuint)sizeof(Services));
            var reads = bound.ForGenerationReads(default, owner);
            Require(reads.HasPlayerRoster == (prefix >= 32) && reads.HasMap == (prefix >= 56),
                "feature availability must follow complete advertised prefix");
        }
        var partial = table;
        partial.ListDoors = null;
        var partialOwner = new NativeGameServices(token, &partial, (nuint)sizeof(Services));
        var incomplete = partialOwner.ForGenerationReads(default, owner);
        Require(incomplete.HasPlayerRoster && !incomplete.HasMap, "null required Map row provider was accepted");
        try { _ = incomplete.CaptureMap(); throw new InvalidOperationException("missing Map returned default"); }
        catch (NotSupportedException) { }

        var fullOwner = new NativeGameServices(token, &table, (nuint)sizeof(Services));
        using var lifetime = new CancellationTokenSource();
        var current = fullOwner.ForGenerationReads(lifetime.Token, owner);
        PropertyInfo tag = typeof(SlForgeNative).GetProperty("SubscriptionTag",
            BindingFlags.Static | BindingFlags.NonPublic)!;
        object? previous = tag.GetValue(null);
        try
        {
            tag.SetValue(null, new object());
            try { _ = current.ReadPlayerRoster(); throw new InvalidOperationException("foreign generation read succeeded"); }
            catch (GameApiUnavailableException error) when (error.Reason == GameApiUnavailableReason.ContextRejected) { }
            tag.SetValue(null, owner);
            var player = current.ReadPlayerRoster().Single();
            var map = current.CaptureMap();
            Require(player.Handle.Id == 0 && player.Handle.Generation == 8 && player.NetId == 17 && player.PlayerId == 1,
                "roster identity was not copied");
            Require(map.TryGetRoom(map.Doors.Single(), out var room) && room.WorldId == 61
                && map.Pickups.Single().Serial == 17, "shared snapshot lost the copied association");
            lifetime.Cancel();
            try { _ = current.CaptureMap(); throw new InvalidOperationException("retired generation read succeeded"); }
            catch (GameApiUnavailableException error) when (error.Reason == GameApiUnavailableReason.ContextRejected) { }
        }
        finally
        {
            tag.SetValue(null, previous);
            fullOwner.Revoke();
        }
        Console.WriteLine("PASS: optional roster/map prefix, capability shape, scoped identities and snapshots");
    }

    private static int Offset(string name) => Marshal.OffsetOf<Services>(name).ToInt32();

    private static int CopyProbe<T>(nint context, T* output, int capacity, int* count, T value) where T : unmanaged
    {
        if (context != 185 || count == null) return 1;
        *count = 1;
        if (output == null) return capacity == 0 ? 0 : 3;
        if (capacity < 1) return 4;
        *output = value;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ProbeRoster(nint context, RosterRow* output, int capacity, int* count) =>
        CopyProbe(context, output, capacity, count, new RosterRow {
            Handle = new EntityHandle { Id = 0, Generation = 8 }, NetId = 17, PlayerId = 1
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ProbeRooms(nint context, RoomRow* output, int capacity, int* count) =>
        CopyProbe(context, output, capacity, count, new RoomRow { WorldId = 61, HasLight = 1 });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ProbeDoors(nint context, DoorRow* output, int capacity, int* count) =>
        CopyProbe(context, output, capacity, count, new DoorRow {
            Handle = new EntityHandle { Id = 25, Generation = 21 }, Room = 0
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ProbePickups(nint context, PickupRow* output, int capacity, int* count) =>
        CopyProbe(context, output, capacity, count, new PickupRow {
            Handle = new EntityHandle { Id = 26, Generation = 22 }, ItemType = 14, Serial = 17,
            Rotation = new Vec4f { W = 1 }, SavedAmmo = -1
        });
}
