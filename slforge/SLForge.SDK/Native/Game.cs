using System.Runtime.InteropServices;

namespace SLForge.SDK.Native;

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

    // Generated records are pinned by VerifyGeneratedLayout (sizes, alignments
    // and every field offset, emitted by slforge-export from the Rust
    // contracts). Only the hand-written base PlayerInfoNative is pinned here.
    internal static string RuntimeContract()
    {
        VerifyLayout();
        return AbiManifest;
    }

    internal static void VerifyLayout()
    {
        VerifyGeneratedLayout();
        string[] slots = [ "Ctx", "PlayerInfo", "PlayerGetHealth", "PlayerSetHealth", "ObjectExists", "PlayerHandle", "ObjectHandle" ];
        for (int i = 0; i < slots.Length; ++i)
            if (Marshal.OffsetOf<GameApiNative>(slots[i]) != i * IntPtr.Size)
                throw new ArgumentException($"ABI slot mismatch for {slots[i]}");
        if (sizeof(PlayerInfoNative) != 16 ||
            System.Runtime.InteropServices.Marshal.OffsetOf<PlayerInfoNative>(nameof(PlayerInfoNative.PlayerId)) != 8)
            throw new ArgumentException("ABI layout mismatch for PlayerInfoNative");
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
        System.Threading.Volatile.Write(ref ownerThread, System.Environment.CurrentManagedThreadId);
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
        if (owner != System.Environment.CurrentManagedThreadId)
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
