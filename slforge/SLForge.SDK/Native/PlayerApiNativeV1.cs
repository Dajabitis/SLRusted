using System.Numerics;
using System.Runtime.InteropServices;
using System.Text;

namespace SLForge.SDK;

public static unsafe partial class SlForgeGame
{
    private static PlayerApiNativeV1 playerApi;
    private static int playerApiReady;
    internal const int MaxPlayerEntries = 4096;
    internal const int MaxPlayerText = 16384;

    /// <summary>Negotiated extension availability, not permission to access live state.</summary>
    public static bool HasPlayerApiV1 => System.Threading.Volatile.Read(ref playerApiReady) != 0;

    internal static void SetPlayerApi(PlayerApiNativeV1 api)
    {
        Ensure();
        if (api.List == null || api.State == null || api.Nickname == null || api.Inventory == null ||
            api.Ammo == null || api.SetMaxHealth == null || api.Teleport == null)
            throw new ArgumentException("Incomplete player extension", nameof(api));
        playerApi = api;
        System.Threading.Volatile.Write(ref playerApiReady, 1);
    }

    internal static void ResetPlayerApi()
    {
        System.Threading.Volatile.Write(ref playerApiReady, 0);
        playerApi = default;
    }

    private static void EnsurePlayerApi()
    {
        Ensure();
        if (!HasPlayerApiV1)
            throw new NotSupportedException("The host does not provide the SLForge player extension V1");
    }

    // The operation is synchronous on the owner thread. The two calls cannot overlap a tick.
    // Status 4 is reserved for an undersized buffer in this extension only. Never return partial data.
    private unsafe delegate int CopyBuffer<T>(T* output, int capacity, int* count) where T : unmanaged;

    private static T[] ReadBuffer<T>(CopyBuffer<T> call, int limit) where T : unmanaged
    {
        int count = 0;
        Check(call(null, 0, &count));
        for (int attempt = 0; attempt < 2; attempt++)
        {
            if (count < 0 || count > limit) throw new GameApiCallException(3);
            if (count == 0) return Array.Empty<T>();
            var result = new T[count];
            int written = 0;
            int status;
            fixed (T* pointer = result) status = call(pointer, count, &written);
            if (status == 4 && written > count)
            {
                count = written;
                continue;
            }
            Check(status);
            if (written < 0 || written > count) throw new GameApiCallException(3);
            if (written != count) Array.Resize(ref result, written);
            return result;
        }
        throw new GameApiCallException(4);
    }

    /// <summary>Count-only probe of the list protocol (no buffer, no entries built).</summary>
    internal static int ReadPlayerHandleCount()
    {
        EnsurePlayerApi();
        int count = 0;
        Check(playerApi.List(Api.Ctx, null, 0, &count));
        if (count < 0 || count > MaxPlayerEntries) throw new GameApiCallException(3);
        return count;
    }

    internal static EntityHandle[] ReadPlayerHandles()
    {
        EnsurePlayerApi();
        return ReadBuffer<EntityHandle>((p, n, c) => playerApi.List(Api.Ctx, p, n, c), MaxPlayerEntries);
    }

    /// <summary>False when the player generation is gone; context/thread errors still throw.</summary>
    internal static bool TryReadPlayerState(EntityHandle handle, out PlayerStateNativeV1 value)
    {
        EnsurePlayerApi();
        value = default;
        var result = default(PlayerStateNativeV1);
        int status = playerApi.State(Api.Ctx, handle, &result);
        if (status == 2) return false;
        Check(status);
        if (result.Alive is not (0 or 1) || result.HasHealth is not (0 or 1) ||
            result.CurrentSerial > ushort.MaxValue) throw new GameApiCallException(3);
        value = result;
        return true;
    }

    internal static PlayerStateNativeV1 ReadPlayerState(EntityHandle handle) =>
        TryReadPlayerState(handle, out var value) ? value
        : throw new GameEntityUnavailableException($"Player handle {handle} is unavailable");

    internal static string ReadNickname(EntityHandle handle)
    {
        EnsurePlayerApi();
        var bytes = ReadBuffer<byte>((p, n, c) => playerApi.Nickname(Api.Ctx, handle, p, n, c), MaxPlayerText);
        return new UTF8Encoding(false, true).GetString(bytes);
    }

    internal static InventoryEntry[] ReadInventory(EntityHandle handle)
    {
        EnsurePlayerApi();
        return ReadBuffer<InventoryEntry>((p, n, c) => playerApi.Inventory(Api.Ctx, handle, p, n, c), MaxPlayerEntries);
    }

    internal static AmmoEntry[] ReadAmmo(EntityHandle handle)
    {
        EnsurePlayerApi();
        return ReadBuffer<AmmoEntry>((p, n, c) => playerApi.Ammo(Api.Ctx, handle, p, n, c), MaxPlayerEntries);
    }

    internal static void SetPlayerMaxHealth(EntityHandle handle, float value)
    {
        EnsurePlayerApi();
        if (!float.IsFinite(value) || value < 0) throw new ArgumentOutOfRangeException(nameof(value));
        Check(playerApi.SetMaxHealth(Api.Ctx, handle, value));
    }

    internal static bool TryTeleportPlayer(EntityHandle handle, Vector3 position)
    {
        EnsurePlayerApi();
        if (!float.IsFinite(position.X) || !float.IsFinite(position.Y) || !float.IsFinite(position.Z))
            throw new ArgumentOutOfRangeException(nameof(position));
        int status = playerApi.Teleport(Api.Ctx, handle, position.X, position.Y, position.Z);
        if (status == 2) return false;
        Check(status);
        return true;
    }
}
