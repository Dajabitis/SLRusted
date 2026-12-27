using System.Buffers.Binary;
using System.Diagnostics.CodeAnalysis;
using System.Numerics;
using System.Text;
using SLForge.SDK.World;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    // As in gameplay/corpses.rs.
    private const int RagdollFixedBytes = 79, RagdollMostBytes = 1200;

    internal static IReadOnlyList<uint> RagdollIds()
    {
        EnsureGameplayApi();
        uint[] ids = new uint[64];
        while (true)
        {
            int count = 0, result;
            fixed (uint* p = ids)
                result = gameplayApi.Ragdolls(Api.Ctx, p, ids.Length, &count);
            // The buffer is too small.
            if (result == 4 && count > ids.Length)
            {
                ids = new uint[count];
                continue;
            }
            Check(result);
            ValidateCount(count, ids.Length);
            return ids[..count];
        }
    }

    internal static bool ReadRagdoll(uint netId, [NotNullWhen(true)] out RagdollDetails? ragdoll)
    {
        EnsureGameplayApi();
        ragdoll = null;
        byte* bytes = stackalloc byte[RagdollMostBytes];
        int count = 0;
        if (!Accepted(gameplayApi.RagdollDetails(Api.Ctx, netId, bytes, RagdollMostBytes, &count)))
            return false;
        ValidateCount(count, RagdollMostBytes);
        if (count < RagdollFixedBytes)
            throw InvalidResult();
        ReadOnlySpan<byte> all = new(bytes, count);
        int at = 0;
        int role = Int(all, ref at), owner = Int(all, ref at);
        ushort serial = BinaryPrimitives.ReadUInt16LittleEndian(all[at..]);
        double time = BinaryPrimitives.ReadDoubleLittleEndian(all[(at + 2)..]);
        at += 10;
        Vector3 position = Vector(all, ref at);
        Quaternion rotation = new(Vector(all, ref at), Float(all, ref at));
        Vector3 scale = Vector(all, ref at);
        int room = Int(all, ref at), kind = Int(all, ref at), translation = Int(all, ref at), subtype = Int(all, ref at), weapon = Int(all, ref at);
        ragdoll = new(netId, (RoleTypeId)role, Encoding.UTF8.GetString(all[RagdollFixedBytes..]), owner, serial, time, position, rotation, scale,
            room < 0 ? null : room, kind, (byte)translation, subtype, weapon, all[at] != 0);
        return true;
    }

    private static int Int(ReadOnlySpan<byte> all, ref int at)
    {
        at += sizeof(int);
        return BinaryPrimitives.ReadInt32LittleEndian(all[(at - sizeof(int))..]);
    }

    private static float Float(ReadOnlySpan<byte> all, ref int at) => BitConverter.Int32BitsToSingle(Int(all, ref at));
    private static Vector3 Vector(ReadOnlySpan<byte> all, ref int at) => new(Float(all, ref at), Float(all, ref at), Float(all, ref at));

    internal static bool SpawnRagdoll(RoleTypeId role, string nickname, Vector3 position, Quaternion rotation, Vector3 scale, uint cause,
        EntityHandle owner, out uint netId)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(nickname);
        byte[] name = Encoding.UTF8.GetBytes(nickname);
        float* pose = stackalloc float[10];
        Pose(pose, position, rotation, scale);
        uint id = 0;
        bool done;
        fixed (byte* p = name.Length == 0 ? Nothing : name)
            done = Accepted(gameplayApi.RagdollSpawn(Api.Ctx, (int)role, owner, cause, pose, p, name.Length, &id));
        netId = id;
        return done;
    }

    private static void Pose(float* pose, Vector3 position, Quaternion rotation, Vector3 scale)
    {
        (pose[0], pose[1], pose[2]) = (position.X, position.Y, position.Z);
        (pose[3], pose[4], pose[5], pose[6]) = (rotation.X, rotation.Y, rotation.Z, rotation.W);
        (pose[7], pose[8], pose[9]) = (scale.X, scale.Y, scale.Z);
    }

    internal static bool DestroyCorpse(uint netId)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.CorpseDestroy(Api.Ctx, netId));
    }

    internal static bool NextPocketItem(out PocketItem item)
    {
        EnsureGameplayApi();
        int what = 0;
        uint netId = 0;
        float* at = stackalloc float[3];
        Check(gameplayApi.PocketNext(Api.Ctx, &what, &netId, at));
        item = new(netId, what == 2, new(at[0], at[1], at[2]));
        return what != 0;
    }

    internal static bool DoPocketItem(int what, uint netId, Vector3 at)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.PocketDo(Api.Ctx, what, netId, at.X, at.Y, at.Z));
    }

    internal static bool SpawnSinkhole(Vector3 position, Quaternion rotation, Vector3 scale, out uint netId)
    {
        EnsureGameplayApi();
        float* pose = stackalloc float[10];
        Pose(pose, position, rotation, scale);
        uint id = 0;
        bool done = Accepted(gameplayApi.SinkholeSpawn(Api.Ctx, pose, &id));
        netId = id;
        return done;
    }

    internal static bool ImpactModule(out ItemTypeId weapon, out byte index)
    {
        EnsureGameplayApi();
        int type = 0, module = 0;
        bool found = Accepted(gameplayApi.ImpactModule(Api.Ctx, &type, &module));
        (weapon, index) = ((ItemTypeId)type, (byte)module);
        return found;
    }

    internal static void SendAutosync(ItemTypeId type, ushort serial, ReadOnlySpan<byte> payload)
    {
        EnsureGameplayApi();
        fixed (byte* p = payload.IsEmpty ? Nothing : payload)
            Check(gameplayApi.AutosyncSend(Api.Ctx, (int)type, serial, p, payload.Length));
    }

    internal static byte[] RelativePosition(Vector3 at)
    {
        EnsureGameplayApi();
        const int Most = 16;
        byte* bytes = stackalloc byte[Most];
        int count = 0;
        Check(gameplayApi.RelativePosition(Api.Ctx, at.X, at.Y, at.Z, bytes, Most, &count));
        ValidateCount(count, Most);
        return new ReadOnlySpan<byte>(bytes, count).ToArray();
    }
}
