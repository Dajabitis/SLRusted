using System.Numerics;
using System.Text;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    internal static byte[] CustomItemIdBytes(string value, string paramName)
    {
        ArgumentException.ThrowIfNullOrEmpty(value);
        if (value.Length > 128 || value.Any(char.IsWhiteSpace) || value.Any(char.IsControl) ||
            value.Contains('/') || value.Contains('\\') || value is "." or "..")
            throw new ArgumentException($"Invalid custom item identifier '{value}'", paramName);
        var bytes = new UTF8Encoding(false, true).GetBytes(value);
        if (bytes.Length > 128) throw new ArgumentException($"Invalid custom item identifier '{value}'", paramName);
        return bytes;
    }

    internal static bool CustomItemRegister(string id, ItemTypeId appearance, string owner, out ulong generation)
    {
        EnsureGameplayApi();
        if (!Enum.IsDefined(appearance))
            throw new ArgumentOutOfRangeException(nameof(appearance));
        var idBytes = CustomItemIdBytes(id, nameof(id));
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        generation = 0;
        fixed (byte* idPtr = idBytes)
        fixed (byte* ownerPtr = ownerBytes)
        {
            ulong gen = 0;
            int status = gameplayApi.CustomItemRegister(Api.Ctx, idPtr, idBytes.Length, (int)appearance,
                ownerPtr, ownerBytes.Length, &gen);
            if (status == 2) return false;
            Check(status);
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
            if (status == 2) return 0;
            Check(status);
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
            if (status == 2) return false;
            Check(status);
            if (rawSerial > ushort.MaxValue) throw new GameApiCallException(3);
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
            throw new ArgumentOutOfRangeException(nameof(position), "Custom item pose must be finite");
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
            if (status == 2) return false;
            Check(status);
            if (rawSerial > ushort.MaxValue) throw new GameApiCallException(3);
            serial = (ushort)rawSerial;
            generation = gen;
        }
        return true;
    }

    internal static bool CustomItemSetState(ushort serial, ulong generation, string state)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(state);
        if (state.Contains('\0')) throw new ArgumentException("Custom item state must not contain NUL", nameof(state));
        var bytes = new UTF8Encoding(false, true).GetBytes(state);
        if (bytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(state));
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.CustomItemSetState(Api.Ctx, serial, generation, p, bytes.Length));
    }

    internal static bool TryCustomItemGetState(ushort serial, ulong generation, out string state)
    {
        EnsureGameplayApi();
        state = string.Empty;
        int written = 0;
        int status = gameplayApi.CustomItemGetState(Api.Ctx, serial, generation, null, 0, &written);
        if (status == 2) return false;
        Check(status);
        if (written < 0 || written > 16384) throw new GameApiCallException(3);
        var bytes = new byte[written];
        if (bytes.Length == 0)
        {
            state = string.Empty;
            return true;
        }
        int written2 = 0;
        fixed (byte* p = bytes)
            status = gameplayApi.CustomItemGetState(Api.Ctx, serial, generation, p, bytes.Length, &written2);
        if (status == 2) return false;
        Check(status);
        if (written2 < 0 || written2 > bytes.Length) throw new GameApiCallException(3);
        state = new UTF8Encoding(false, true).GetString(bytes, 0, written2);
        return true;
    }

    internal static bool CustomItemDestroy(ushort serial, ulong generation)
    { EnsureGameplayApi(); return Accepted(gameplayApi.CustomItemDestroy(Api.Ctx, serial, generation)); }

    internal static bool TryCustomItemTypeOf(ushort serial, ulong generation, out string typeId)
    {
        EnsureGameplayApi();
        typeId = string.Empty;
        int written = 0;
        int status = gameplayApi.CustomItemTypeOf(Api.Ctx, serial, generation, null, 0, &written);
        if (status == 2) return false;
        Check(status);
        if (written < 0 || written > 128) throw new GameApiCallException(3);
        var bytes = new byte[written];
        if (bytes.Length == 0) return false;
        int written2 = 0;
        fixed (byte* p = bytes)
            status = gameplayApi.CustomItemTypeOf(Api.Ctx, serial, generation, p, bytes.Length, &written2);
        if (status == 2) return false;
        Check(status);
        if (written2 < 0 || written2 > bytes.Length) throw new GameApiCallException(3);
        typeId = new UTF8Encoding(false, true).GetString(bytes, 0, written2);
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
