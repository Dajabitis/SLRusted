namespace SLForge.SDK.World;

public readonly record struct WarheadSnapshot(bool IsEnabled, bool IsInProgress, bool IsDetonated, bool IsDeadmanStarted, double SecondsRemaining, bool IsLocked = false)
{
    internal static WarheadSnapshot From(WarheadStateNative raw) => new(raw.Enabled != 0, raw.InProgress != 0,
        raw.Detonated != 0, raw.DeadmanStarted != 0, raw.Remaining, raw.Locked != 0);
}

public static class Warhead
{
    public static bool TryRead(out WarheadSnapshot snapshot) => SlForgeGame.TryWarhead(out snapshot);
    /// <param name="cooldown">Seconds until it can be started again after a stop.</param>
    /// <param name="isUnlocked">Whether a card has opened the cover of the button on the surface.</param>
    public static bool TryReadPanel(out float cooldown, out bool isUnlocked) => SlForgeGame.TryWarheadPanel(out cooldown, out isUnlocked);
    /// <summary>Starts the detonation countdown manually (panel/admin semantics). False when locked, on cooldown, or already running.</summary>
    public static bool TryStart() => SlForgeGame.WarheadStart();
    /// <summary>Cancels a running countdown. False when locked, inside the inevitable window, or not running.</summary>
    public static bool TryCancel() => SlForgeGame.WarheadCancel();
    /// <summary>Forces the countdown clock to the given remaining seconds (0..3600; 0 expires on the next tick, like admin instant). Refused (false) while locked or after detonation.</summary>
    public static bool TryForceTime(float seconds) => SlForgeGame.WarheadForceTime(seconds);
    /// <summary>Locks/unlocks manual warhead activation. False without a warhead controller.</summary>
    public static bool TrySetLocked(bool locked) => SlForgeGame.WarheadSetLocked(locked);
    /// <summary>Enables/disables the warhead-room lever panel. False when no internal panel exists.</summary>
    public static bool TrySetEnabled(bool enabled) => SlForgeGame.WarheadSetEnabled(enabled);
}
