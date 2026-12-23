namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>
/// Lifecycle states of a <see cref="PluginGeneration"/>.
/// Valid transitions:
/// Created -> Enabled | Unloaded;
/// Enabled -> Draining | Disabled | Unloaded;
/// Draining -> Disabled | Unloaded;
/// Disabled -> Unloaded;
/// Unloaded is terminal.
/// </summary>
public enum GenerationState
{
    /// <summary>Allocated but not enabled; no callback may run.</summary>
    Created = 0,

    /// <summary>Enabled and accepting work; callbacks may run.</summary>
    Enabled = 1,

    /// <summary>No new work is accepted; existing in-flight callbacks are completing.</summary>
    Draining = 2,

    /// <summary>No work accepted and no callbacks in flight; waiting for unload.</summary>
    Disabled = 3,

    /// <summary>Terminal state: every lease was revoked and no work may execute.</summary>
    Unloaded = 4
}
