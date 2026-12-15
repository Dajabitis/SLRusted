using System.Text;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    internal static bool CustomEffectRegister(string id, string owner, float tickIntervalSeconds, out ulong generation)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(tickIntervalSeconds) || tickIntervalSeconds < 0.05f || tickIntervalSeconds > 60f)
            throw new ArgumentOutOfRangeException(nameof(tickIntervalSeconds));
        var idBytes = CustomItemIdBytes(id, nameof(id));
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        generation = 0;
        fixed (byte* idPtr = idBytes)
        fixed (byte* ownerPtr = ownerBytes)
        {
            ulong gen = 0;
            int status = gameplayApi.CustomEffectRegister(Api.Ctx, idPtr, idBytes.Length,
                ownerPtr, ownerBytes.Length, tickIntervalSeconds, &gen);
            if (!Accepted(status))
            {
                return false;
            }
            generation = gen;
            return true;
        }
    }

    internal static int CustomEffectUnregisterOwner(string owner)
    {
        EnsureGameplayApi();
        var ownerBytes = CustomItemIdBytes(owner, nameof(owner));
        int removed = 0;
        fixed (byte* ownerPtr = ownerBytes)
        {
            int status = gameplayApi.CustomEffectUnregisterOwner(Api.Ctx, ownerPtr, ownerBytes.Length, &removed);
            if (!Accepted(status))
            {
                return 0;
            }
            return removed;
        }
    }

    internal static bool CustomEffectUnregisterType(string typeId, ulong generation)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        int removed = 0;
        fixed (byte* typePtr = typeBytes)
            return Accepted(gameplayApi.CustomEffectUnregisterType(Api.Ctx, typePtr,
                typeBytes.Length, generation, &removed));
    }

    internal static ulong[] CustomEffectList(EntityHandle h, ulong incarnation, string typeId)
    {
        EnsureGameplayApi();
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        return ReadBuffer<ulong>((p, n, c) =>
        {
            fixed (byte* typePtr = typeBytes)
                return gameplayApi.CustomEffectList(Api.Ctx, h, incarnation, typePtr,
                    typeBytes.Length, p, n, c);
        }, MaxPlayerEntries);
    }

    internal static bool CustomEffectApply(EntityHandle h, string typeId, float intensity,
        float durationSeconds, float healPerSecond, string state, out ulong generation)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(state);
        if (!float.IsFinite(intensity) || intensity < 0 || intensity > 10000f)
            throw new ArgumentOutOfRangeException(nameof(intensity));
        if (!float.IsFinite(durationSeconds) || durationSeconds <= 0 || durationSeconds > 3600f)
            throw new ArgumentOutOfRangeException(nameof(durationSeconds));
        if (!float.IsFinite(healPerSecond) || healPerSecond < 0 || healPerSecond > 1000f)
            throw new ArgumentOutOfRangeException(nameof(healPerSecond));
        if (state.Contains('\0'))
            throw new ArgumentException("Custom effect state must not contain NUL", nameof(state));
        var typeBytes = CustomItemIdBytes(typeId, nameof(typeId));
        var stateBytes = new UTF8Encoding(false, true).GetBytes(state);
        if (stateBytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(state));
        generation = 0;
        fixed (byte* typePtr = typeBytes)
        fixed (byte* statePtr = stateBytes)
        {
            ulong gen = 0;
            int status = gameplayApi.CustomEffectApply(Api.Ctx, h, typePtr, typeBytes.Length,
                intensity, durationSeconds, healPerSecond, statePtr, stateBytes.Length, &gen);
            if (!Accepted(status))
            {
                return false;
            }
            generation = gen;
            return true;
        }
    }

    internal static bool CustomEffectRemove(EntityHandle h, ulong incarnation, ulong generation)
    { EnsureGameplayApi(); return Accepted(gameplayApi.CustomEffectRemove(Api.Ctx, h, incarnation, generation)); }

    internal static bool TryCustomEffectInfo(EntityHandle h, ulong incarnation, ulong generation,
        out float intensity, out float remainingSeconds, out float healPerSecond, out string state)
    {
        EnsureGameplayApi();
        intensity = 0;
        remainingSeconds = 0;
        healPerSecond = 0;
        state = string.Empty;
        float rawIntensity = 0, rawRemaining = 0, rawHeal = 0;
        int written = 0;
        int status = gameplayApi.CustomEffectInfo(Api.Ctx, h, incarnation, generation,
            &rawIntensity, &rawRemaining, &rawHeal, null, 0, &written);
        if (!Accepted(status))
        {
            return false;
        }
        ValidateCount(written, 16384);
        var bytes = new byte[written];
        if (bytes.Length > 0)
        {
            int written2 = 0;
            fixed (byte* p = bytes)
                status = gameplayApi.CustomEffectInfo(Api.Ctx, h, incarnation, generation,
                    &rawIntensity, &rawRemaining, &rawHeal, p, bytes.Length, &written2);
            if (!Accepted(status))
            {
                return false;
            }
            ValidateCount(written2, bytes.Length);
            state = new UTF8Encoding(false, true).GetString(bytes, 0, written2);
        }
        intensity = rawIntensity;
        remainingSeconds = rawRemaining;
        healPerSecond = rawHeal;
        return true;
    }

    internal static bool CustomEffectSetState(EntityHandle h, ulong incarnation, ulong generation, string state)
    {
        EnsureGameplayApi();
        ArgumentNullException.ThrowIfNull(state);
        if (state.Contains('\0'))
            throw new ArgumentException("Custom effect state must not contain NUL", nameof(state));
        var bytes = new UTF8Encoding(false, true).GetBytes(state);
        if (bytes.Length > 16384) throw new ArgumentOutOfRangeException(nameof(state));
        fixed (byte* p = bytes)
            return Accepted(gameplayApi.CustomEffectSetState(Api.Ctx, h, incarnation, generation, p, bytes.Length));
    }

    internal static bool CustomEffectUpdateParams(EntityHandle h, ulong incarnation, ulong generation,
        float intensity, float durationSeconds, float healPerSecond)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(intensity) || intensity < 0 || intensity > 10000f)
            throw new ArgumentOutOfRangeException(nameof(intensity));
        if (!float.IsFinite(durationSeconds) || durationSeconds <= 0 || durationSeconds > 3600f)
            throw new ArgumentOutOfRangeException(nameof(durationSeconds));
        if (!float.IsFinite(healPerSecond) || healPerSecond < 0 || healPerSecond > 1000f)
            throw new ArgumentOutOfRangeException(nameof(healPerSecond));
        return Accepted(gameplayApi.CustomEffectUpdateParams(Api.Ctx, h, incarnation, generation,
            intensity, durationSeconds, healPerSecond));
    }
}
