using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Players;

namespace SLForge.SDK.World;

/// <summary>
/// <c>CustomRendering.FogType</c> values (byte enum). The stock client forces the fog a
/// player's <see cref="EffectType.FogControl"/> intensity selects (fog value + 1);
/// this is the only weather-like state a server can control on an unmodified client.
/// There is no server-controllable falling snow: the only snow particles are baked
/// into the client's Christmas surface prefab.
/// </summary>
public enum FogType : byte
{
    None = 0,
    Inside = 1,
    Outside = 2,
    Decontamination = 3,
    Amnesia = 4,
    Nuke = 5,
    Scp244 = 6,
    BecomingFlamingo = 7,
    HalloweenInside = 8,
    HalloweenOutside = 9,
    ChristmasInside = 10,
    ChristmasOutside = 11,
    PocketDimension = 12,
}

/// <summary>Per-player environment control (forced fog).</summary>
public static class Environment
{
    /// <summary>Forces <paramref name="fog"/> for one player. False for out-of-range
    /// values or when the effect cannot be set on that player.</summary>
    public static bool TrySetFog(Player player, FogType fog)
    {
        if ((byte)fog > (byte)FogType.PocketDimension) return false;
        return player.Effects.TrySet(EffectType.FogControl, (byte)((byte)fog + 1));
    }

    public static void SetFog(Player player, FogType fog)
    {
        if (!TrySetFog(player, fog))
            throw new GameEntityUnavailableException($"Fog cannot be set on this player");
    }

    /// <summary>Clears the player's forced fog.</summary>
    public static bool TryClearFog(Player player) => player.Effects.TryDisable(EffectType.FogControl);

    public static void ClearFog(Player player)
    {
        if (!TryClearFog(player))
            throw new GameEntityUnavailableException($"Fog cannot be cleared on this player");
    }

    /// <summary>
    /// Reads the current owner-side fog override, not the client's rendered fog.
    /// A successful null means no override; <see cref="FogType.None"/> is an
    /// explicit override. False means the player or intensity could not be read
    /// as a known state. Uses the usual owner-thread context.
    /// </summary>
    public static bool TryReadForcedFog(Player player, out FogType? overrideMode)
    {
        overrideMode = null;
        if (!player.Effects.TryGetIntensity(EffectType.FogControl, out var intensity)) return false;
        if (intensity == 0) return true;
        if (intensity > (byte)FogType.PocketDimension + 1) return false;
        overrideMode = (FogType)(intensity - 1);
        return true;
    }

    /// <summary>Reads the player's forced fog. False when no fog is forced
    /// (<paramref name="fog"/> is then <see cref="FogType.None"/>) or the player is gone.</summary>
    public static bool TryGetFog(Player player, out FogType fog)
    {
        fog = FogType.None;
        if (!player.Effects.TryGetIntensity(EffectType.FogControl, out var intensity)) return false;
        if (intensity == 0 || intensity > (byte)FogType.PocketDimension + 1) return false;
        fog = (FogType)(intensity - 1);
        return true;
    }
}
