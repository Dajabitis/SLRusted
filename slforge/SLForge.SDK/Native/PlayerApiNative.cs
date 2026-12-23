using System.Numerics;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    private static PlayerApiNative playerApi;
    private static int playerApiReady;
    internal const int MaxPlayerEntries = 4096;
    internal const int MaxPlayerText = 16384;

    /// <summary>Negotiated extension availability, not permission to access live state.</summary>
    public static bool HasPlayerApiV1 => System.Threading.Volatile.Read(ref playerApiReady) != 0;

    internal static void SetPlayerApi(PlayerApiNative api)
    {
        Ensure();
        ValidateRequiredSlots(in api);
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
        {
            throw new NotSupportedException("The host does not provide the SLForge player extension V1");
        }
    }

    /// <summary>Count-only probe of the list protocol (no buffer, no entries built).</summary>
    internal static int ReadPlayerHandleCount()
    {
        EnsurePlayerApi();
        int count = 0;
        Check(playerApi.List(Api.Ctx, null, 0, &count));
        ValidateCount(count, MaxPlayerEntries);
        return count;
    }

    internal static EntityHandle[] ReadPlayerHandles()
    {
        EnsurePlayerApi();
        return ReadBuffer<EntityHandle>((p, n, c) => playerApi.List(Api.Ctx, p, n, c), MaxPlayerEntries);
    }

    /// <summary>False when the player generation is gone; context/thread errors still throw.</summary>
    internal static bool TryReadPlayerState(EntityHandle handle, out PlayerStateNative value)
    {
        EnsurePlayerApi();
        value = default;
        var result = default(PlayerStateNative);
        int status = playerApi.State(Api.Ctx, handle, &result);
        if (!Accepted(status))
        {
            return false;
        }
        if (result.Alive is not (0 or 1) || result.HasHealth is not (0 or 1) ||
            result.CurrentSerial > ushort.MaxValue)
        {
            throw InvalidResult();
        }
        value = result;
        return true;
    }

    internal static PlayerStateNative ReadPlayerState(EntityHandle handle) =>
        TryReadPlayerState(handle, out var value) ? value
        : throw new GameEntityUnavailableException($"Player handle {handle} is unavailable");

    internal static string ReadNickname(EntityHandle handle)
    {
        EnsurePlayerApi();
        var bytes = ReadBuffer<byte>((p, n, c) => playerApi.Nickname(Api.Ctx, handle, p, n, c), MaxPlayerText);
        return GameText.Decode(bytes, bytes.Length);
    }

    internal static string? ReadUserId(EntityHandle handle)
    {
        EnsurePlayerApi();
        var bytes = ReadBuffer<byte>((p, n, c) => playerApi.UserId(Api.Ctx, handle, p, n, c), MaxPlayerText);
        return bytes.Length == 0 ? null : GameText.Decode(bytes, bytes.Length);
    }

    internal static InventoryEntry[] ReadInventory(EntityHandle handle)
    {
        EnsurePlayerApi();
        var entries = ReadBuffer<InventoryEntry>((p, n, c) => playerApi.Inventory(Api.Ctx, handle, p, n, c), MaxPlayerEntries);
        foreach (var entry in entries)
            if (entry.Generation == 0 || entry.Serial is 0 or > ushort.MaxValue) throw InvalidResult();
        return entries;
    }

    internal static AmmoEntry[] ReadAmmo(EntityHandle handle)
    {
        EnsurePlayerApi();
        return ReadBuffer<AmmoEntry>((p, n, c) => playerApi.Ammo(Api.Ctx, handle, p, n, c), MaxPlayerEntries);
    }

    internal static bool SetReserveAmmo(EntityHandle handle, ItemTypeId type, ushort amount)
    {
        EnsurePlayerApi();
        return Accepted(playerApi.SetReserveAmmo(Api.Ctx, handle, (int)type, amount));
    }

    internal static bool SetMagazine(EntityHandle handle, ushort serial, ulong generation, int rounds)
    {
        EnsurePlayerApi();
        return Accepted(playerApi.SetMagazine(Api.Ctx, handle, serial, generation, rounds));
    }

    internal static void SetPlayerMaxHealth(EntityHandle handle, float value)
    {
        EnsurePlayerApi();
        if (!float.IsFinite(value) || value < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(value));
        }
        Check(playerApi.SetMaxHealth(Api.Ctx, handle, value));
    }

    internal static bool TryTeleportPlayer(EntityHandle handle, Vector3 position)
    {
        EnsurePlayerApi();
        if (!float.IsFinite(position.X) || !float.IsFinite(position.Y) || !float.IsFinite(position.Z))
        {
            throw new ArgumentOutOfRangeException(nameof(position));
        }
        int status = playerApi.Teleport(Api.Ctx, handle, position.X, position.Y, position.Z);
        return Accepted(status);
    }
}
