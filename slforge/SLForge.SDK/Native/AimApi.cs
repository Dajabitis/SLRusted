using System.Numerics;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    private const int LongestName = 256;
    /// <summary>More chambers or floors than anything of the game has.</summary>
    private const int MostParts = 64;

    internal static bool TryAim(Vector3 origin, Vector3 direction, float maxDistance, uint mask, out AimHit hit)
    {
        EnsureGameplayApi();
        CheckFinite(origin, nameof(origin));
        CheckFinite(direction, nameof(direction));
        if (direction == Vector3.Zero)
            throw new ArgumentException("Expected a direction", nameof(direction));
        if (!(maxDistance is >= 0 and <= 4096))
            throw new ArgumentOutOfRangeException(nameof(maxDistance));
        float* ray = stackalloc float[] { origin.X, origin.Y, origin.Z, direction.X, direction.Y, direction.Z, maxDistance };
        int* facts = stackalloc int[5];
        float* place = stackalloc float[7];
        byte* name = stackalloc byte[LongestName];
        int count = 0;
        hit = default;
        if (!Accepted(gameplayApi.RayAim(Api.Ctx, ray, mask, facts, place, name, LongestName, &count)) || count < 0)
            return false;
        hit = new((AimTarget)facts[0], unchecked((uint)facts[1]), facts[2], System.Text.Encoding.UTF8.GetString(name, count),
            new(place[0], place[1], place[2]), new(place[3], place[4], place[5]), place[6], facts[3], unchecked((uint)facts[4]));
        return true;
    }

    internal static bool TryPlayerView(EntityHandle h, out PlayerView view)
    {
        EnsureGameplayApi();
        float* v = stackalloc float[5];
        bool ok = Accepted(gameplayApi.PlayerCamera(Api.Ctx, h, v));
        view = ok ? new(new(v[0], v[1], v[2]), v[3], v[4]) : default;
        return ok;
    }

    internal static bool TryDoorDetails(uint netId, uint component, out DoorDetails details)
    {
        EnsureGameplayApi();
        int* facts = stackalloc int[4];
        float* times = stackalloc float[3];
        bool ok = Accepted(gameplayApi.DoorFacts(Api.Ctx, netId, component, facts, times));
        details = ok ? new((DoorKind)facts[0], (ushort)facts[1], facts[2] != 0, facts[3] != 0, times[0], times[1], times[2]) : default;
        return ok;
    }

    internal static bool DenyDoor(uint netId, uint component, ushort permissions)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.DoorDeny(Api.Ctx, netId, component, permissions));
    }

    internal static bool TryLocker(uint netId, out LockerSnapshot locker)
    {
        EnsureGameplayApi();
        int* facts = stackalloc int[MostParts];
        int count = 0;
        locker = default;
        if (!Accepted(gameplayApi.LockerFacts(Api.Ctx, netId, facts, MostParts, &count)) || count < 1)
            return false;
        var chambers = new LockerChamberSnapshot[count - 1];
        for (int i = 0; i < chambers.Length; i++)
        {
            int chamber = facts[i + 1];
            chambers[i] = new((ushort)(chamber & 0xFFFF), (chamber & 1 << 16) != 0, (chamber & 1 << 17) != 0);
        }
        locker = new(netId, (LockerKind)facts[0], chambers);
        return true;
    }

    internal static bool SetLockerOpen(uint netId, byte chamber, bool open)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.LockerChange(Api.Ctx, netId, chamber, 0, open ? 1 : 0));
    }

    internal static bool DenyLocker(uint netId, byte chamber, ushort permissions)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.LockerChange(Api.Ctx, netId, chamber, 1, permissions));
    }

    internal static bool TryElevator(int group, out ElevatorSnapshot elevator)
    {
        const int Before = 5;
        EnsureGameplayApi();
        int* facts = stackalloc int[MostParts];
        float* times = stackalloc float[3];
        int count = 0;
        elevator = default;
        if (!Accepted(gameplayApi.ElevatorFacts(Api.Ctx, group, facts, MostParts, &count, times)) || count < Before)
            return false;
        var doors = new uint[count - Before];
        for (int i = 0; i < doors.Length; i++)
            doors[i] = unchecked((uint)facts[Before + i]);
        elevator = new((ElevatorGroup)group, (ElevatorSequence)facts[0], facts[1], facts[2], (DoorLockReason)facts[3],
            (DoorLockReason)facts[4], times[0], times[1], times[2], doors);
        return true;
    }

    internal static bool TryWarheadPanel(out float cooldown, out bool isUnlocked)
    {
        EnsureGameplayApi();
        float left = 0;
        int unlocked = 0;
        bool ok = Accepted(gameplayApi.WarheadPanel(Api.Ctx, &left, &unlocked));
        (cooldown, isUnlocked) = ok ? (left, unlocked != 0) : default;
        return ok;
    }

    private enum ThrowableChange { Owner, Push, Fuse, Shatter, Force }

    private static bool ChangeThrowable(uint netId, ThrowableChange change, EntityHandle owner = default, Vector3 values = default)
    {
        EnsureGameplayApi();
        CheckFinite(values, nameof(values));
        float* v = stackalloc float[] { values.X, values.Y, values.Z };
        return Accepted(gameplayApi.ThrowableChange(Api.Ctx, netId, (int)change, owner, v));
    }

    internal static bool SetThrowableOwner(uint netId, EntityHandle owner) => ChangeThrowable(netId, ThrowableChange.Owner, owner);
    internal static bool PushThrowable(uint netId, Vector3 velocity) => ChangeThrowable(netId, ThrowableChange.Push, values: velocity);
    internal static bool ForceThrowable(uint netId, Vector3 force) => ChangeThrowable(netId, ThrowableChange.Force, values: force);
    internal static bool ShatterThrowable(uint netId) => ChangeThrowable(netId, ThrowableChange.Shatter);

    internal static bool FuseThrowable(uint netId, float seconds)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(seconds);
        return ChangeThrowable(netId, ThrowableChange.Fuse, values: new(seconds, 0, 0));
    }

    internal static bool ThrowGrenade(EntityHandle owner, ItemTypeId type, Vector3 at, Quaternion turn, Vector3 velocity, float fuse, out uint netId)
    {
        EnsureGameplayApi();
        CheckFinite(at, nameof(at));
        CheckFinite(velocity, nameof(velocity));
        turn = Quaternion.Normalize(turn);
        float* v = stackalloc float[] { at.X, at.Y, at.Z, turn.X, turn.Y, turn.Z, turn.W, velocity.X, velocity.Y, velocity.Z, fuse };
        uint id = 0;
        bool ok = Accepted(gameplayApi.GrenadeThrow(Api.Ctx, owner, (int)type, v, &id));
        netId = id;
        return ok;
    }

    private static void CheckFinite(Vector3 value, string name)
    {
        if (!float.IsFinite(value.X) || !float.IsFinite(value.Y) || !float.IsFinite(value.Z))
            throw new ArgumentOutOfRangeException(name);
    }
}
