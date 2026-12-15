using System.Numerics;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    internal static byte[] CustomItemIdBytes(string value, string paramName)
    {
        ArgumentException.ThrowIfNullOrEmpty(value);
        if (value.Length > GameText.MaxCustomIdBytes || value.Any(char.IsWhiteSpace) || value.Any(char.IsControl) ||
            value.Contains('/') || value.Contains('\\') || value is "." or "..")
        {
            throw new ArgumentException($"Invalid custom item identifier '{value}'", paramName);
        }
        var bytes = GameText.Encode(value);
        if (bytes.Length > GameText.MaxCustomIdBytes)
        {
            throw new ArgumentException($"Invalid custom item identifier '{value}'", paramName);
        }
        return bytes;
    }

    internal static bool CustomItemRegister(string id, ItemTypeId appearance, string owner, out ulong generation)
    {
        EnsureGameplayApi();
        if (!Enum.IsDefined(appearance))
        {
            throw new ArgumentOutOfRangeException(nameof(appearance));
        }
        var idBytes = CustomItemIdBytes(id, nameof(id));
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        generation = 0;
        fixed (byte* idPtr = idBytes)
        fixed (byte* ownerPtr = ownerBytes)
        {
            ulong gen = 0;
            int status = gameplayApi.CustomItemRegister(Api.Ctx, idPtr, idBytes.Length, (int)appearance,
                ownerPtr, ownerBytes.Length, &gen);
            if (!Accepted(status))
            {
                return false;
            }
            generation = gen;
            return true;
        }
    }

    internal static int CustomItemUnregisterOwner(string owner)
    {
        EnsureGameplayApi();
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        int destroyed = 0;
        fixed (byte* ownerPtr = ownerBytes)
        {
            int status = gameplayApi.CustomItemUnregisterOwner(Api.Ctx, ownerPtr, ownerBytes.Length, &destroyed);
            if (!Accepted(status))
            {
                return 0;
            }
            return destroyed;
        }
    }

    internal static bool CustomItemSpawnToPlayer(EntityHandle h, string typeId, out ushort serial, out ulong generation)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        serial = 0;
        generation = 0;
        fixed (byte* typePtr = typeBytes)
        {
            uint rawSerial = 0;
            ulong gen = 0;
            int status = gameplayApi.CustomItemSpawnPlayer(Api.Ctx, h, typePtr, typeBytes.Length, &rawSerial, &gen);
            if (!Accepted(status))
            {
                return false;
            }
            if (rawSerial > ushort.MaxValue)
            {
                throw InvalidResult();
            }
            serial = (ushort)rawSerial;
            generation = gen;
        }
        return true;
    }

    internal static bool CustomItemSpawnWorld(string typeId, Vector3 position, Quaternion rotation,
        out ushort serial, out ulong generation)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(position.X) || !float.IsFinite(position.Y) || !float.IsFinite(position.Z) ||
            !float.IsFinite(rotation.X) || !float.IsFinite(rotation.Y) || !float.IsFinite(rotation.Z) ||
            !float.IsFinite(rotation.W))
        {
            throw new ArgumentOutOfRangeException(nameof(position), "Custom item pose must be finite");
        }
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        serial = 0;
        generation = 0;
        fixed (byte* typePtr = typeBytes)
        {
            uint rawSerial = 0;
            ulong gen = 0;
            int status = gameplayApi.CustomItemSpawnWorld(Api.Ctx, typePtr, typeBytes.Length,
                position.X, position.Y, position.Z, rotation.X, rotation.Y, rotation.Z, rotation.W,
                &rawSerial, &gen);
            if (!Accepted(status))
            {
                return false;
            }
            if (rawSerial > ushort.MaxValue)
            {
                throw InvalidResult();
            }
            serial = (ushort)rawSerial;
            generation = gen;
        }
        return true;
    }

    internal static bool CustomItemSetState(ushort serial, ulong generation, string state)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(state);
        if (state.Contains('\0'))
        {
            throw new ArgumentException("Custom item state must not contain NUL", nameof(state));
        }
        var bytes = GameText.Encode(state, GameText.MaxCustomStateBytes, nameof(state));
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.CustomItemSetState(Api.Ctx, serial, generation, p, bytes.Length));
    }

    internal static bool TryCustomItemGetState(ushort serial, ulong generation, out string state)
    {
        EnsureGameplayApi();
        return TryReadCustomItemText(gameplayApi.CustomItemGetState, serial, generation,
            GameText.MaxCustomStateBytes, emptyProbeIsSuccess: true, out state);
    }

    internal static bool CustomItemDestroy(ushort serial, ulong generation)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.CustomItemDestroy(Api.Ctx, serial, generation));
    }

    internal static bool TryCustomItemTypeOf(ushort serial, ulong generation, out string typeId)
    {
        EnsureGameplayApi();
        return TryReadCustomItemText(gameplayApi.CustomItemTypeOf, serial, generation,
            GameText.MaxCustomIdBytes, emptyProbeIsSuccess: false, out typeId);
    }

    // These two ABI slots share a signature, not the list retry protocol.
    // Avoid capturing serial/generation in a managed delegate on each read.
    private static bool TryReadCustomItemText(
        delegate* unmanaged[Cdecl]<IntPtr, uint, ulong, byte*, int, int*, int> copy,
        ushort serial, ulong generation, int limit, bool emptyProbeIsSuccess, out string result)
    {
        result = string.Empty;
        int count = 0;
        if (!Accepted(copy(Api.Ctx, serial, generation, null, 0, &count)))
        {
            return false;
        }

        ValidateCount(count, limit);
        if (count == 0)
        {
            // Empty state is valid; a type identifier is required.
            return emptyProbeIsSuccess;
        }

        var bytes = new byte[count];
        int written = 0;
        fixed (byte* pointer = bytes)
        {
            if (!Accepted(copy(Api.Ctx, serial, generation, pointer, count, &written)))
            {
                return false;
            }
        }

        result = GameText.Decode(bytes, written);
        return true;
    }

    internal static bool CustomItemUnregisterType(string typeId, ulong generation)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        int destroyed = 0;
        fixed (byte* typePtr = typeBytes)
            return Accepted(gameplayApi.CustomItemUnregisterType(Api.Ctx, typePtr,
                typeBytes.Length, generation, &destroyed));
    }
}
