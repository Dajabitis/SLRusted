namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>Whether deferred work is bound to the current round or explicitly global.</summary>
public enum DeferredScope
{
    /// <summary>
    /// Round-scoped (the default). Work is invalidated when the <see cref="RoundEpoch"/>
    /// captured at scheduling time stops being current (round end or new session).
    /// </summary>
    Generation = 0,

    /// <summary>
    /// Explicit opt-in to outlive a round: the epoch check is skipped. Generation
    /// liveness and token validation still apply. Use only for work that really
    /// must survive round changes.
    /// </summary>
    Global = 1
}
