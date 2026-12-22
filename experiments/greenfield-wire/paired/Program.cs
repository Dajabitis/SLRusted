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
                NativeLibrary.GetExport(library, "probe_healed_services");
            Events full = EventProvider.Create();
            int capacity = sizeof(Events);
            Require(capacity == 144 && full.Bytes == 144 && full.GeneratorActivationStopped != null && full.LockerToggled != null && sizeof(Services) == 64,
                "physical Events and Services sizes");
            // Standalone fixture models the default offer. Real admission and canaries
            // are tested through GameIngress.GetGameEvents in Host.GameContracts.
            const uint defaultOffer = 56;
            Events now = default;
            Buffer.MemoryCopy(&full, &now, capacity, (long)defaultOffer);
            now.Bytes = defaultOffer;
            Require(now.BeforeDamage == null && now.GeneratorStarted == null, "default advertised Events prefix");
            Events generatorOnly = default;
            Buffer.MemoryCopy(&full, &generatorOnly, capacity, 96L);
            generatorOnly.Bytes = 96;
            Require(generatorOnly.GeneratorActivationStopped != null && generatorOnly.DoorInteracted == null,
                "events/generator-only advertised 96 with zero facility tail");
            Events facilityOnly = default;
            Buffer.MemoryCopy(&full, &facilityOnly, capacity, 120L);
            facilityOnly.Bytes = 120;
            facilityOnly.GeneratorStarted = null;
            facilityOnly.GeneratorEngaged = null;
            facilityOnly.GeneratorUnlocked = null;
            facilityOnly.GeneratorDoorToggled = null;
            facilityOnly.GeneratorActivationStopped = null;
            Require(facilityOnly.Bytes == 120 && facilityOnly.GeneratorActivationStopped == null &&
                facilityOnly.DoorInteracted != null && facilityOnly.ElevatorUsed != null && facilityOnly.LockerToggled != null,
                "events/facility-only advertised 120 with no generator callback");
            Require(full.Bytes == 144 && full.RoundRestarted != null && full.GeneratorActivationStopped != null && full.DoorInteracted != null &&
                full.ElevatorUsed != null && full.LockerToggled != null, "events/full new table at 144");
            Require(inspect(&now, (nuint)capacity, Token, 1) == 15 && GameIngress.AdsCalls == 1, "events/current ADS");

            Require(inspect(&now, (nuint)capacity, Token, 2) == 15 && GameIngress.HealedCalls == 1, "events/current Healed");

            Require(inspect(&now, (nuint)capacity, Token, 3) == 15 && GameIngress.DropCalls == 1,
                "events/current drop handles a zero pickup id");

            byte* beforeDrop = stackalloc byte[40];
            Buffer.MemoryCopy(&now, beforeDrop, 40L, 40L);
            *(uint*)beforeDrop = 40;
            Require(inspect(beforeDrop, 40, Token, 0) == 7 &&
                inspect(beforeDrop, 40, Token, 3) == 0 && GameIngress.DropCalls == 1,
                "events/full previous prefix does not offer drop");

            Events damageOnly = now;
            damageOnly.Bytes = 48;
            damageOnly.BeforeDamage = &GameIngress.BeforeDamage;
            Require(inspect(&damageOnly, 48, Token, 3) == 0 &&
                inspect(&damageOnly, 48, Token, 4) == 1 && GameIngress.DropCalls == 1,
                "events/damage-only prefix exposes the decision, never the drop callback");

            // This older allocation ends after the mandatory pickup callback.
            nint* old = stackalloc nint[2];
            Buffer.MemoryCopy(&now, old, 16L, 16L);
            *(uint*)old = 16;
            Require(inspect(old, 16, Token, 0) == 1, "events/old absent ADS");

            Events notOffered = now;
            notOffered.PlayerHealed = null;
            Require(inspect(&notOffered, (nuint)capacity, Token, 0) == 11 &&
                inspect(&notOffered, (nuint)capacity, Token, 2) == 0 && GameIngress.HealedCalls == 1,
                "events/optional Healed absent in a full-length table");

            byte* previous = stackalloc byte[24];
            Buffer.MemoryCopy(&now, previous, 24L, 24L);
            *(uint*)previous = 24;
            Require(inspect(previous, 24, Token, 0) == 3 && inspect(previous, 24, Token, 2) == 0,
                "events/old absent Healed");

            byte* future = stackalloc byte[capacity + 8];
            new Span<byte>(future, capacity + 8).Fill(0x5c);
            Buffer.MemoryCopy(&now, future, (long)capacity + 8, (long)capacity);
            *(uint*)future = (uint)capacity + 8;
            Require(inspect(future, (nuint)capacity + 8, Token, 0) == 15, "events/future prefix");

            now.Bytes = (uint)capacity + 8;
            Require(inspect(&now, (nuint)capacity, Token, 1) == -1, "events/bad extent");
            now.Bytes = defaultOffer;
            now.Major++;
            Require(inspect(&now, (nuint)capacity, Token, 1) == -2, "events/incompatible major");
            now.Major--;
            now.ItemPickedUp = null;
            Require(inspect(&now, (nuint)capacity, Token, 1) == -3, "events/missing required");
            Require(GameIngress.AdsCalls == 1 && GameIngress.HealedCalls == 1 && GameIngress.PickupCalls == 0 && GameIngress.DropCalls == 1, "events/rejections did not dispatch");

            foreach (uint index in new uint[] { 0, 1, 2, 3, 4, 5, 6 })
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
            if (index != 0 && index != 2 && index != 5 && index != 6 || services.TryGetEffectiveViewPosition == null) return 15;
            if (index == 5 || index == 6)
            {
                uint expectedBytes = index == 5 ? 16u : (uint)sizeof(Services);
                if (extent != expectedBytes || services.Bytes != expectedBytes || services.SetEventInterestWord != null) return 19;
            }
            else
            {
                if (services.Bytes != sizeof(Services) || services.SetEventInterestWord == null) return 20;
                const nint eventOwner = 0x1841;
                ulong healed = 1UL << (int)EventSlot.PlayerHealed;
                if (services.SetEventInterestWord(eventOwner, 0, healed) != (int)InterestStatus.Ok ||
                    services.SetEventInterestWord(eventOwner, 1, 0) != (int)InterestStatus.InvalidArgument ||
                    services.SetEventInterestWord(eventOwner, 0, 8) != (int)InterestStatus.InvalidArgument ||
                    services.SetEventInterestWord(context, 0, 0) != (int)InterestStatus.UnknownOwner) return 21;
            }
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
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorStarted(nint token, GeneratorStarted* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorEngaged(nint token, GeneratorEngaged* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorUnlocked(nint token, GeneratorUnlocked* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorDoorToggled(nint token, GeneratorDoorToggled* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorActivationStopped(nint token, GeneratorActivationStopped* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int DoorInteracted(nint token, DoorInteracted* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ElevatorUsed(nint token, ElevatorUsed* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int LockerToggled(nint token, LockerToggled* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoundStarted(nint token, RoundStarted* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoundEnded(nint token, RoundEnded* row) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoundRestarted(nint token) => (int)NotificationStatus.HostError;

    internal static int HealedCalls { get; private set; }
    internal static int DropCalls { get; private set; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int BeforeDamage(nint token, BeforeDamageInput* row, BeforeDamageProposal* proposal) =>
        (int)DecisionStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int TrySealEmptyRoster(nint token) => (int)NotificationStatus.HostError;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemDropped(nint token, ItemDropped* row)
    {
        DropCalls++;
        return token == Program.Token && row != null && row->ConnectionId == 17 && row->NetId == 22 &&
            row->PlayerId == -3 && row->Incarnation == 4 && row->Serial == 65535 && row->ItemType == 25 &&
            row->PickupNetId == 0 && row->Reason == 8
            ? (int)NotificationStatus.Ok : (int)NotificationStatus.InvalidInput;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerHealed(nint token, PlayerHealed* row)
    {
        HealedCalls++;
        return token == Program.Token && row != null && row->ConnectionId == 17 && row->NetId == 22 &&
            row->PlayerId == -3 && row->Incarnation == 4 && row->Amount == 1.5f && row->HealthAfter == 7.25f
            ? (int)NotificationStatus.Ok : (int)NotificationStatus.InvalidInput;
    }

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
