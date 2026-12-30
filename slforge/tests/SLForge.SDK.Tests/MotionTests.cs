using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    static float launchSpeed;
    static Vector3? roomGravity;
    static bool canPickupMove;
    static (float Size, int Audio, int Kind) hitmarker;
    static Vector3 pickupVelocity;

    static void MotionTests()
    {
        var p = Player.GetByConnectionId(ConnectionId);
        Check(p.Movement.TryLaunch(8) && launchSpeed == 8, "launch delegates");
        foreach (float speed in new[] { 0, -1, float.NaN, Movement.MaxLaunchSpeed + 1 })
            Expect<ArgumentOutOfRangeException>(() => p.Movement.TryLaunch(speed));
        Check(!default(Movement).TryLaunch(8), "nobody is not launched");

        Check(p.TryShowHitmarker() && hitmarker == (1, 1, 1), "usual hitmarker");
        Check(p.TryShowHitmarker(2, HitmarkerType.Blocked, playSound: false) && hitmarker == (2, 0, 2), "silent blocked hitmarker");
        Expect<ArgumentOutOfRangeException>(() => p.TryShowHitmarker(float.NaN));
        Expect<ArgumentOutOfRangeException>(() => p.TryShowHitmarker(1, (HitmarkerType)3));
        Check(!default(Player).TryShowHitmarker(), "nobody gets no hitmarker");

        var room = Facility.Rooms[0];
        Check(room.TryGetGravity(out var gravity) && gravity == Movement.DefaultGravity, "usual gravity of a room");
        Check(room.TrySetGravity(new(0, -4.9f, 0)) && room.TryGetGravity(out gravity) && gravity == new Vector3(0, -4.9f, 0), "weak gravity of a room");
        Expect<ArgumentOutOfRangeException>(() => room.TrySetGravity(new(0, float.NaN, 0)));
        Check(room.TryResetGravity() && roomGravity is null, "gravity of a room given back");

        canPickupMove = true;
        pickupVelocity = new(1, 0, 0);
        var at = Pickups.List[0].Position;
        Check(Pickups.Push(at - new Vector3(0, 0, 1), 4, 8) == 1 && pickupVelocity == new Vector3(1, 0, 6), "push is weaker further away");
        Check(Pickups.Push(at - new Vector3(0, 0, 4), 4, 8) == 0 && pickupVelocity == new Vector3(1, 0, 6), "no push from outside the radius");
        Check(Pickups.Push(at, 4, 8) == 1 && pickupVelocity == new Vector3(1, 8, 6), "from the center it goes up");
        Expect<ArgumentOutOfRangeException>(() => Pickups.Push(at, 0, 8));
        Expect<ArgumentOutOfRangeException>(() => Pickups.Push(at, 4, float.NaN));
        canPickupMove = false;
    }

    static int ReadMovingPickup(int* p, int n, int* count)
    {
        if (!canPickupMove) return 2;
        float[] velocity = [pickupVelocity.X, pickupVelocity.Y, pickupVelocity.Z];
        *count = 10;
        for (int i = 0; i < Math.Min(n, *count); i++) p[i] = i < 3 ? BitConverter.SingleToInt32Bits(velocity[i]) : 0;
        return 0;
    }

    static int MovePickup(int what, float* p, int n)
    {
        const int Velocity = 2;
        if (!canPickupMove || what != Velocity || n != 3) return 2;
        pickupVelocity = new(p[0], p[1], p[2]);
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GLaunch(IntPtr c, EntityHandle h, float speed) { int s = GPlayer(h); if (s == 0) launchSpeed = speed; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GHitmarker(IntPtr c, EntityHandle h, float size, int audio, int kind) { int s = GPlayer(h); if (s == 0) hitmarker = (size, audio, kind); return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRoomGravity(IntPtr c, ulong world, uint index, float* gravity)
    {
        (roomGravity ?? Movement.DefaultGravity).CopyTo(new Span<float>(gravity, 3));
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRoomGravitySet(IntPtr c, ulong world, uint index, float* gravity)
    {
        roomGravity = gravity == null ? null : new(gravity[0], gravity[1], gravity[2]);
        return 0;
    }
}
