namespace SLForge.SDK.World;

public readonly record struct RoundSnapshot(bool IsStarted, bool IsSummaryActive, bool IsLocked, double? ElapsedSeconds)
{
    internal static RoundSnapshot From(RoundStateNative raw) => new(raw.Started != 0,
        raw.SummaryActive != 0, raw.Locked != 0, raw.HasLength == 0 ? null : raw.Length);
}

public static class Round
{
    public static RoundSnapshot State => SlForgeGame.ReadRound();
    public static bool TrySetLocked(bool locked) => SlForgeGame.SetRoundLocked(locked);
    /// <summary>Requests native ForceRoundStart, not an immediate synchronous round spawn.</summary>
    public static bool TryForceStart() => SlForgeGame.ForceStart();
    /// <summary>Cancels a pending round ending. False when no ending is pending.</summary>
    public static bool TryCancelEnding() => SlForgeGame.RoundCancelEnding();
}

public enum WaveType { Ntf = 0, Chaos = 1, NtfMini = 2, ChaosMini = 3 }

public readonly record struct WaveSnapshot(WaveType Type, int Tokens, float Influence, float Threshold,
    float SecondsRemaining, bool IsForcePaused)
{
    internal static WaveSnapshot From(WaveStateNative raw) => new((WaveType)raw.Wave, raw.Tokens,
        raw.Influence, raw.Threshold, raw.TimeLeft, raw.Paused != 0);
}

public static class Respawn
{
    public static IReadOnlyList<WaveSnapshot> Waves => SlForgeGame.ReadWaves();
    /// <summary>Requests a wave through the native scheduler, not an unconditional immediate spawn.</summary>
    public static bool TryRequestWave(WaveType wave) => SlForgeGame.ForceWave(wave);
}
