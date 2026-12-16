using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    internal static RoundSnapshot ReadRound()
    {
        EnsureGameplayApi();
        RoundStateNative raw = default;
        Check(gameplayApi.Round(Api.Ctx, &raw));
        return RoundSnapshot.From(raw);
    }

    internal static bool SetRoundLocked(bool locked)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.RoundLock(Api.Ctx, locked ? 1 : 0));
    }

    internal static bool ForceStart()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ForceStart(Api.Ctx));
    }

    internal static IReadOnlyList<WaveSnapshot> ReadWaves()
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<WaveStateNative>((p, n, c) => gameplayApi.Waves(Api.Ctx, p, n, c), MaxPlayerEntries);
        return Array.AsReadOnly(Array.ConvertAll(raw, WaveSnapshot.From));
    }

    internal static bool ForceWave(WaveType wave)
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.ForceWave(Api.Ctx, (int)wave));
    }

    internal static bool RoundCancelEnding()
    {
        EnsureGameplayApi();
        return Accepted(gameplayApi.RoundCancelEnding(Api.Ctx));
    }
}
