namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>How a scheduled callback stopped being pending.</summary>
public enum DeferredCloseReason
{
    /// <summary>Not closed.</summary>
    None = 0,

    /// <summary>The one-shot callback ran.</summary>
    Completed = 1,

    /// <summary>The owner (or the handle's Dispose) cancelled the work.</summary>
    Cancelled = 2,

    /// <summary>The owning generation unloaded and revoked the work.</summary>
    GenerationUnloaded = 3,

    /// <summary>The owning generation was no longer active (or had no valid generation).</summary>
    StaleGeneration = 4,

    /// <summary>The round epoch captured at scheduling time was no longer current.</summary>
    StaleEpoch = 5,

    /// <summary>The token validator rejected the token.</summary>
    InvalidToken = 6,

    /// <summary>The scheduler was disposed (or the token was cleared).</summary>
    SchedulerDisposed = 7
}
