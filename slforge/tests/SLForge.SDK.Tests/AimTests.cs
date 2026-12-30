using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Native;
using SLForge.SDK.World;

static unsafe partial class Program
{
    static (uint NetId, int Chamber, int What, int Value) lockerChange;
    static (uint NetId, int What, uint Owner, Vector3 Values) throwableChange;
    static float[] thrown = [];

    static void AimTests(Player player)
    {
        Check(Physics.TryAim(new(1, 2, 3), new(0, 0, 2), 70, out var hit, 5) && hit is
            { Target: AimTarget.Locker, NetId: 4_000_000_000, Part: 2, Name: "Collider Keypad", Distance: 7, Layer: 5, Group: 9 }
            && hit.Point == new Vector3(1, 2, 10) && hit.Normal == new Vector3(0, 0, -1), "aim");
        Check(!Physics.TryAim(default, Vector3.UnitY, 1, out _), "aim at nothing");
        Throws<ArgumentException>(() => Physics.TryAim(default, default, 1, out _), "aim without a direction");
        Throws<ArgumentOutOfRangeException>(() => Physics.TryAim(default, Vector3.UnitY, float.NaN, out _), "aim without an end");
        Check(player.Movement.TryGetView(out var view) && view.Position == new Vector3(1, 2, 3) && (view.Forward - Vector3.UnitX).Length() < 1e-5f, "view");
        Check((new PlayerView(default, 0, 90).Forward - Vector3.UnitY).Length() < 1e-5f, "a view up");

        Check(SlForgeGame.TryDoorDetails(7, 1, out var door) && door == new DoorDetails(DoorKind.Checkpoint, 1025, true, false, .5f, 7, 5), "door details");
        Check(SlForgeGame.DenyDoor(7, 1, 1025) && !SlForgeGame.DenyDoor(8, 1, 0), "door denied");

        Check(Lockers.TryRead(7, out var locker) && locker.Kind == LockerKind.RifleRack && locker.Chambers.SequenceEqual(
            [new LockerChamberSnapshot(256, true, false), new LockerChamberSnapshot(0, false, true)]), "locker");
        Check(!Lockers.TryRead(8, out _), "no locker");
        Check(Lockers.TrySetOpen(7, 1, true) && lockerChange == (7, 1, 0, 1), "locker opened");
        Check(Lockers.TryPlayDenied(7, 0, 256) && lockerChange == (7, 0, 1, 256), "locker denied");

        Check(Elevator.TryRead(ElevatorGroup.Scp049, out var elevator) && elevator is { Sequence: ElevatorSequence.Ready, DestinationLevel: 0, NextLevel: 1,
            LocksOfAny: DoorLockReason.Isolation, LocksOfAll: DoorLockReason.None, TravelTime: 4, DoorOpenTime: 2, DoorCloseTime: 3 }
            && elevator.Doors.SequenceEqual([11u, 12u]), "elevator");
        Check(Warhead.TryReadPanel(out float cooldown, out bool isUnlocked) && cooldown == 40 && isUnlocked, "warhead panel");

        Check(Throwables.TrySetOwner(7, player) && throwableChange == (7, 0, player.Handle.Id, default), "throwable owner");
        Check(Throwables.TryPush(7, new(1, 2, 3)) && throwableChange == (7, 1, 0, new Vector3(1, 2, 3)), "throwable pushed");
        Check(Throwables.TrySetFuse(7, 2.5f) && throwableChange == (7, 2, 0, new Vector3(2.5f, 0, 0)), "throwable fuse");
        Check(Throwables.TryShatter(7) && throwableChange.What == 3, "throwable shattered");
        Check(Throwables.TryAddForce(7, new(4, 5, 6)) && throwableChange == (7, 4, 0, new Vector3(4, 5, 6)), "throwable force");
        Throws<ArgumentOutOfRangeException>(() => Throwables.TrySetFuse(7, -1), "fuse before now");
        Throws<ArgumentOutOfRangeException>(() => Throwables.TryPush(7, new(float.NaN, 0, 0)), "push to nowhere");
        Check(Throwables.TryThrow(ItemTypeId.GrenadeHe, new(1, 2, 3), new(0, 0, 0, 2), new(4, 5, 6), player, out uint netId, 1.5f) && netId == 77
            && thrown.SequenceEqual([1f, 2, 3, 0, 0, 0, 1, 4, 5, 6, 1.5f]), "grenade thrown");
    }

    static void Throws<T>(Action action, string what) where T : Exception
    {
        try { action(); }
        catch (T) { return; }
        Check(false, what);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GAim(IntPtr c, float* ray, uint mask, int* facts, float* place, byte* name, int capacity, int* count)
    {
        *count = -1;
        if (mask != 5)
            return 0;
        Fill(facts, 4, unchecked((int)4_000_000_000), 2, 5, 9);
        Fill(place, ray[0], ray[1], ray[2] + 7, 0, 0, -1, 7);
        *count = "Collider Keypad"u8.Length;
        "Collider Keypad"u8.CopyTo(new Span<byte>(name, capacity));
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCamera(IntPtr c, EntityHandle h, float* view) { int s = GPlayer(h); if (s == 0) Fill(view, 1, 2, 3, 90, 0); return s; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDoorFacts(IntPtr c, uint netId, uint component, int* facts, float* times)
    {
        if ((netId, component) != (7, 1))
            return 2;
        Fill(facts, 4, 1025, 1, 0);
        Fill(times, .5f, 7, 5);
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDoorDeny(IntPtr c, uint netId, uint component, int permissions) => (netId, component, permissions) == (7, 1, 1025) ? 0 : 2;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GLockerFacts(IntPtr c, uint netId, int* facts, int capacity, int* count)
    {
        if (netId != 7)
            return 2;
        Fill(facts, 3, 256 | 1 << 16, 1 << 17);
        *count = 3;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GLockerChange(IntPtr c, uint netId, int chamber, int what, int value) { lockerChange = (netId, chamber, what, value); return 0; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GElevatorFacts(IntPtr c, int group, int* facts, int capacity, int* count, float* times)
    {
        if (group != (int)ElevatorGroup.Scp049)
            return 2;
        Fill(facts, 5, 0, 1, 256, 0, 11, 12);
        Fill(times, 4, 2, 3);
        *count = 7;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GWarheadPanel(IntPtr c, float* cooldown, int* unlocked) { (*cooldown, *unlocked) = (40, 1); return 0; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GThrowableChange(IntPtr c, uint netId, int what, EntityHandle owner, float* values)
    {
        throwableChange = (netId, what, owner.Id, new(values[0], values[1], values[2]));
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GGrenadeThrow(IntPtr c, EntityHandle owner, int item, float* values, uint* netId)
    {
        thrown = new ReadOnlySpan<float>(values, 11).ToArray();
        *netId = 77;
        return GPlayer(owner);
    }

    static void Fill<T>(T* to, params ReadOnlySpan<T> values) where T : unmanaged => values.CopyTo(new Span<T>(to, values.Length));
}
