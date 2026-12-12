using System.Runtime.InteropServices;

namespace SLForge.SDK;

[StructLayout(LayoutKind.Sequential)]
public readonly struct EntityHandle(uint id, uint generation) : IEquatable<EntityHandle>
{
    public uint Id { get; } = id;
    public uint Generation { get; } = generation;
    public bool Equals(EntityHandle other) => Id == other.Id && Generation == other.Generation;
    public override bool Equals(object? obj) => obj is EntityHandle other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Id, Generation);
    public override string ToString() => $"{Id}:{Generation}";
    /// <summary>A generation was assigned; this does not prove that the entity still exists.</summary>
    public bool IsAssigned => Generation != 0;
    public static bool operator ==(EntityHandle left, EntityHandle right) => left.Equals(right);
    public static bool operator !=(EntityHandle left, EntityHandle right) => !left.Equals(right);
}

[StructLayout(LayoutKind.Sequential)]
internal struct PlayerInfoNative
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public int Exists;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct GameApiNative
{
    public IntPtr Ctx;
    public delegate* unmanaged[Cdecl]<IntPtr, EntityHandle, PlayerInfoNative*, int> PlayerInfo;
    public delegate* unmanaged[Cdecl]<IntPtr, EntityHandle, float*, int> PlayerGetHealth;
    public delegate* unmanaged[Cdecl]<IntPtr, EntityHandle, float, int> PlayerSetHealth;
    public delegate* unmanaged[Cdecl]<IntPtr, EntityHandle, int*, int> ObjectExists;
    public delegate* unmanaged[Cdecl]<IntPtr, int, EntityHandle*, int> PlayerHandle;
    public delegate* unmanaged[Cdecl]<IntPtr, uint, EntityHandle*, int> ObjectHandle;
}

public static unsafe partial class SlForgeGame
{
    internal static GameApiNative Api;
    internal static int ApiReady;
    static int ownerThread;

    // Independent layout expectations (x64): a field swap between same-sized
    // fields changes offsets, not sizes, so both are pinned here.
    internal static void VerifyLayout()
    {
        static void Size<T>(int expected) where T : unmanaged
        {
            if (sizeof(T) != expected)
                throw new ArgumentException($"ABI layout mismatch for {typeof(T).Name}: {sizeof(T)} != {expected}");
        }
        Size<PlayerInfoNative>(16);
        Size<PlayerStateNativeV1>(56);
        Size<InventoryEntry>(8);
        Size<AmmoEntry>(8);
        Size<FirearmStateNativeV1>(32);
        Size<PickupStateNativeV1>(52);
        Size<RoomStateNativeV1>(40);
        Size<DoorStateNativeV1>(44);
        Size<RoundStateNativeV1>(24);
        Size<WaveStateNativeV1>(24);
        Size<ToyStateNativeV1>(48);
        Size<WarheadStateNativeV1>(24);
        Size<CombatStatsNativeV1>(16);
        Size<PoseNativeV1>(40);
        Size<PrimitiveNativeV1>(64);
        Size<PrivateVisualNativeV1>(16);
        if (System.Runtime.InteropServices.Marshal.OffsetOf<PlayerStateNativeV1>(nameof(PlayerStateNativeV1.Incarnation)) != 48 ||
            System.Runtime.InteropServices.Marshal.OffsetOf<RoundStateNativeV1>(nameof(RoundStateNativeV1.Length)) != 16 ||
            System.Runtime.InteropServices.Marshal.OffsetOf<WarheadStateNativeV1>(nameof(WarheadStateNativeV1.Remaining)) != 16)
            throw new ArgumentException("ABI field offset mismatch");
    }

    internal static void SetApi(GameApiNative api)
    {
        VerifyLayout();
        // Preserve the ABI-2 layout; reject incomplete tables before publishing them.
        if (api.PlayerInfo == null || api.PlayerGetHealth == null || api.PlayerSetHealth == null ||
            api.ObjectExists == null || api.PlayerHandle == null || api.ObjectHandle == null)
            throw new ArgumentException("Incomplete game API table", nameof(api));
        ResetPlayerApi();
        ResetGameplayApi();
        ResetWorldApi();
        Api = api;
        System.Threading.Volatile.Write(ref ApiReady, 1);
        System.Threading.Volatile.Write(ref ownerThread, Environment.CurrentManagedThreadId);
    }
    internal static void Reset()
    {
        System.Threading.Volatile.Write(ref ownerThread, 0);
        ResetPlayerApi();
        ResetGameplayApi();
        ResetWorldApi();
        ApiReady = 0;
        Api = default;
    }

    static void Ensure()
    {
        int owner = System.Threading.Volatile.Read(ref ownerThread);
        if (owner == 0)
            throw new GameApiUnavailableException(GameApiUnavailableReason.HostNotConfigured);
        if (owner != Environment.CurrentManagedThreadId)
            throw new GameApiUnavailableException(GameApiUnavailableReason.WrongThread);
        if (System.Threading.Volatile.Read(ref ApiReady) == 0)
            throw new GameApiUnavailableException(GameApiUnavailableReason.HostNotConfigured);
    }

    static void Check(int status)
    {
        if (status == 0) return;
        throw status switch
        {
            1 => new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected),
            2 => new GameEntityUnavailableException("Entity or requested component is missing or stale"),
            3 => new GameApiArgumentException(),
            _ => new GameApiCallException(status)
        };
    }

    public static bool TryGetPlayer(EntityHandle handle, out Player player)
    {
        Ensure();
        var info = default(PlayerInfoNative);
        var status = Api.PlayerInfo(Api.Ctx, handle, &info);
        if (status == 2) { player = default; return false; }
        Check(status);
        if (info.Exists == 0) { player = default; return false; }
        player = new Player(handle, info.ConnectionId, info.NetId, info.PlayerId);
        return true;
    }

    public static bool TryGetPlayer(int connectionId, out Player player)
    {
        Ensure();
        var handle = default(EntityHandle);
        var status = Api.PlayerHandle(Api.Ctx, connectionId, &handle);
        if (status == 2) { player = default; return false; }
        Check(status);
        return TryGetPlayer(handle, out player);
    }

    public static bool TryGetObject(uint netId, out GameObject obj)
    {
        Ensure();
        var handle = default(EntityHandle);
        var status = Api.ObjectHandle(Api.Ctx, netId, &handle);
        if (status == 2) { obj = default; return false; }
        Check(status);
        var candidate = new GameObject(handle);
        if (!candidate.Exists) { obj = default; return false; }
        obj = candidate;
        return true;
    }

    public static float GetPlayerHealth(EntityHandle handle)
    {
        Ensure();
        float value = 0;
        Check(Api.PlayerGetHealth(Api.Ctx, handle, &value));
        return value;
    }

    /// <summary>Returns false for a missing entity or health component, not a rejected context.</summary>
    public static bool TryGetPlayerHealth(EntityHandle handle, out float value)
    {
        Ensure();
        float nativeValue = 0;
        var status = Api.PlayerGetHealth(Api.Ctx, handle, &nativeValue);
        if (status == 2) { value = default; return false; }
        Check(status);
        value = nativeValue;
        return true;
    }

    public static void SetPlayerHealth(EntityHandle handle, float value)
    {
        Ensure();
        Check(Api.PlayerSetHealth(Api.Ctx, handle, value));
    }

    public static bool ObjectExists(EntityHandle handle)
    {
        Ensure();
        int exists = 0;
        var status = Api.ObjectExists(Api.Ctx, handle, &exists);
        if (status == 2) return false;
        Check(status);
        return exists != 0;
    }
}
