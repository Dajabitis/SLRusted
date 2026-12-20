using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

internal static unsafe class Program
{
    internal const nint Token = 0x2417;

    private static int Main(string[] args)
    {
        if (args.Length != 1 || !Path.IsPathFullyQualified(args[0])) return 64;
        nint library = NativeLibrary.Load(args[0]);
        try
        {
            var inspect = (delegate* unmanaged[Cdecl]<void*, nuint, nint, uint, int>)NativeLibrary.GetExport(library, "inspect_events");
            var probe = (delegate* unmanaged[Cdecl]<uint, delegate* unmanaged[Cdecl]<void*, nuint, nint, uint, int>, int>)
                NativeLibrary.GetExport(library, "probe_services");
            Events now = EventProvider.Create();
            int capacity = sizeof(Events);
            Require(capacity == 24 && now.Bytes == 24 && sizeof(Services) == 16, "managed/physical ADS prefix");
            Require(inspect(&now, (nuint)capacity, Token, 2) == 0, "events/old managed provider does not offer Healed");
            Require(inspect(&now, (nuint)capacity, Token, 1) == 3 && GameIngress.AdsCalls == 1, "events/current ADS");

            // This older allocation ends after the mandatory pickup callback.
            nint* old = stackalloc nint[2];
            Buffer.MemoryCopy(&now, old, 16L, 16L);
            *(uint*)old = 16;
            Require(inspect(old, 16, Token, 0) == 1, "events/old absent ADS");

            // The newer native reader recognizes the first optional trailing slot. Keep it null;
            // only the final eight bytes are unknown to both sides of this pair.
            const int futureCapacity = 40;
            byte* future = stackalloc byte[futureCapacity];
            new Span<byte>(future, futureCapacity).Clear();
            new Span<byte>(future + 32, 8).Fill(0x5c);
            Buffer.MemoryCopy(&now, future, futureCapacity, capacity);
            *(uint*)future = futureCapacity;
            Require(inspect(future, futureCapacity, Token, 0) == 3 && inspect(future, futureCapacity, Token, 2) == 0,
                "events/future prefix");

            now.Bytes += 8;
            Require(inspect(&now, (nuint)capacity, Token, 1) == -1, "events/bad extent");
            now.Bytes -= 8;
            now.Major++;
            Require(inspect(&now, (nuint)capacity, Token, 1) == -2, "events/incompatible major");
            now.Major--;
            now.ItemPickedUp = null;
            Require(inspect(&now, (nuint)capacity, Token, 1) == -3, "events/missing required");
            Require(GameIngress.AdsCalls == 1 && GameIngress.PickupCalls == 0, "events/rejections did not dispatch");

            foreach (uint index in new uint[] { 0, 1, 2, 3, 4 })
                Require(probe(index, &ObserveServices) == 0, $"services/{index}");
            return 0;
        }
        finally { NativeLibrary.Free(library); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ObserveServices(void* bytes, nuint extent, nint context, uint index)
    {
        try
        {
            BindResult bound = NativeServicesBinding.Bind(bytes, extent, out Services services);
            if (index == 3) return bound == BindResult.BadExtent && services.TryGetEffectiveViewPosition == null ? 0 : 11;
            if (index == 4) return bound == BindResult.UnsupportedMajor && services.TryGetEffectiveViewPosition == null ? 0 : 12;
            if (bound != BindResult.Ok) return 13;
            if (index == 1) return services.Bytes == 8 && services.TryGetEffectiveViewPosition == null ? 0 : 14;
            if (index == 0 && extent != 24 || index == 2 && extent != 32) return 19;
            if (index != 0 && index != 2 || services.Bytes != sizeof(Services) || services.TryGetEffectiveViewPosition == null) return 15;
            EntityHandle player = new() { Id = 42, Generation = 9 };
            Vec3f value = default;
            if (services.TryGetEffectiveViewPosition(context, player, &value) != (int)ReadStatus.Ok ||
                value.X != 1.5f || value.Y != -2.25f || value.Z != 7.75f) return 16;
            player.Generation++;
            value = new() { X = 19, Y = 21, Z = 23 };
            return services.TryGetEffectiveViewPosition(context, player, &value) == (int)ReadStatus.Unavailable &&
                value.X == 19 && value.Y == 21 && value.Z == 23 ? 0 : 17;
        }
        catch (Exception error) { Console.Error.WriteLine(error); return 18; }
    }

    private static void Require(bool condition, string name)
    {
        if (!condition) throw new InvalidOperationException(name);
        Console.WriteLine($"PASS {name}");
    }
}

internal static unsafe class GameIngress
{
    internal static int AdsCalls { get; private set; }
    internal static int PickupCalls { get; private set; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemPickedUp(nint context, ItemPickedUp* value)
    {
        PickupCalls++;
        return (int)NotificationStatus.InvalidInput;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int FirearmAdsChanged(nint context, FirearmAdsChanged* row)
    {
        AdsCalls++;
        return context == Program.Token && row != null && row->Incarnation == 0x0102030405060708UL &&
            row->Connection == 17 && row->Net == 22 && row->Player == -3 && row->Serial == 3501 &&
            row->ItemType == 25 && row->Aimed == 1 && row->Reserved == 0
            ? (int)NotificationStatus.Ok : (int)NotificationStatus.InvalidInput;
    }
}
