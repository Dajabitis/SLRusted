using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    const uint CorpseId = 900;
    static readonly List<string> CorpseCalls = [];
    static int pocketTurn;

    static void CorpseTests()
    {
        Check(Ragdolls.List.Count == 100 && Ragdolls.List[99] == CorpseId, "more ragdolls than the first buffer holds");
        Check(Ragdolls.TryRead(CorpseId, out var body) && body is
        {
            NetId: CorpseId, Role: RoleTypeId.Scientist, OwnerPlayerId: 7, Serial: 3, CreationTime: 12.5, Room: 4, Nickname: "Zoë",
            DamageKind: 10, DamageTranslation: 2, DamageSubtype: 1, DamageWeapon: 20, IsConsumed: true,
        }, "ragdoll read");
        Check(body!.Position == new Vector3(1, 2, 3) && body.Rotation == Quaternion.Identity && body.Scale == new Vector3(5), "ragdoll pose");
        Check(!Ragdolls.TryRead(1, out _), "no such ragdoll");
        Check(Ragdolls.TrySpawn(RoleTypeId.Scientist, "Zoë", new(1, 2, 3), Quaternion.Identity, out uint made, CorpseId) && made == 901, "ragdoll made");
        Check(Ragdolls.TryDestroy(CorpseId) && !Ragdolls.TryDestroy(1), "ragdoll destroyed");
        Check(PocketItems.TryTake(out var warned) && warned == new PocketItem(5, false, new(1, 2, 3)), "warning taken");
        Check(PocketItems.TryTake(out var falls) && falls == new PocketItem(5, true, new(1, 2, 3)), "return taken");
        Check(!PocketItems.TryTake(out _), "nothing more falls");
        PocketItems.Warn(new(1, 2, 3));
        Check(PocketItems.TryReturn(5, new(1, 2, 3)), "item returned");
        Check(GameVisuals.TrySpawnSinkhole(default, Quaternion.Identity, Vector3.One, out uint hole) && hole == 902, "sinkhole made");
        Check(GameVisuals.TryGetImpactModule(out var weapon, out byte index) && (int)weapon == 20 && index == 6, "impact module");
        GameVisuals.SendItemMessage(weapon, 0, [6, 0, 2]);
        Check(GameVisuals.WriteRelativePosition(new(1, 2, 3)) is [9, 1, 2, 3], "relative position");
        Check(CorpseCalls.SequenceEqual(["made Zoë 900", "do 1 0", "do 2 5", "sent 20 3"]), "what the server was told");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRagdolls(IntPtr c, uint* ids, int capacity, int* count)
    {
        *count = 100;
        if (capacity < 100) return 4;
        for (int i = 0; i < 100; i++) ids[i] = CorpseId - 99 + (uint)i;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRagdollDetails(IntPtr c, uint id, byte* bytes, int capacity, int* count)
    {
        if (id != CorpseId) return 2;
        using MemoryStream stream = new();
        using BinaryWriter writer = new(stream);
        writer.Write(6);
        writer.Write(7);
        writer.Write((ushort)3);
        writer.Write(12.5);
        foreach (float part in new float[] { 1, 2, 3, 0, 0, 0, 1, 5, 5, 5 }) writer.Write(part);
        foreach (int part in new[] { 4, 10, 2, 1, 20 }) writer.Write(part);
        writer.Write(true);
        writer.Write(Encoding.UTF8.GetBytes("Zoë"));
        byte[] all = stream.ToArray();
        *count = all.Length;
        if (all.Length > capacity) return 4;
        all.CopyTo(new Span<byte>(bytes, capacity));
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRagdollSpawn(IntPtr c, int role, SLForge.SDK.EntityHandle owner, uint cause, float* pose, byte* name, int length, uint* id)
    {
        if (role != 6 || pose[2] != 3 || pose[6] != 1 || pose[7] != 0) return 3;
        CorpseCalls.Add($"made {Encoding.UTF8.GetString(name, length)} {cause}");
        *id = 901;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCorpseDestroy(IntPtr c, uint id) => id == CorpseId ? 0 : 2;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPocketNext(IntPtr c, int* what, uint* id, float* at)
    {
        *what = pocketTurn < 2 ? ++pocketTurn : 0;
        *id = 5;
        (at[0], at[1], at[2]) = (1, 2, 3);
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPocketDo(IntPtr c, int what, uint id, float x, float y, float z)
    {
        CorpseCalls.Add($"do {what} {id}");
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSinkholeSpawn(IntPtr c, float* pose, uint* id)
    {
        *id = 902;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GImpactModule(IntPtr c, int* type, int* index)
    {
        (*type, *index) = (20, 6);
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GAutosyncSend(IntPtr c, int type, int serial, byte* bytes, int length)
    {
        CorpseCalls.Add($"sent {type} {length}");
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRelativePosition(IntPtr c, float x, float y, float z, byte* bytes, int capacity, int* count)
    {
        (bytes[0], bytes[1], bytes[2], bytes[3]) = (9, (byte)x, (byte)y, (byte)z);
        *count = 4;
        return 0;
    }
}
