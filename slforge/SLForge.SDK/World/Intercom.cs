namespace SLForge.SDK.World;

/// <summary>Intercom states (`Intercom.State` wire values; NotFound has no setter).</summary>
public enum IntercomState
{
    Ready = 0,
    Starting = 1,
    InUse = 2,
    Cooldown = 3,
}

/// <summary>Intercom state operations.</summary>
public static class Intercom
{
    /// <summary>Forces the intercom state (admin timeout semantics for Cooldown).</summary>
    public static bool TrySetState(IntercomState state) => SlForgeGame.IntercomSetState(state);
}
