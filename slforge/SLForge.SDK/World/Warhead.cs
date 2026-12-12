namespace SLForge.SDK.World;

public readonly record struct WarheadSnapshot(bool IsEnabled, bool IsInProgress, bool IsDetonated, bool IsDeadmanStarted, double SecondsRemaining)
{
    internal static WarheadSnapshot From(WarheadStateNative raw) => new(raw.Enabled != 0, raw.InProgress != 0,
        raw.Detonated != 0, raw.DeadmanStarted != 0, raw.Remaining);
}

public static class Warhead
{
    public static bool TryRead(out WarheadSnapshot snapshot) => SlForgeGame.TryWarhead(out snapshot);
}
