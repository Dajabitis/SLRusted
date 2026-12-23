namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>
/// The ownership identity of a plugin generation, shaped so the event bus can
/// store it on subscriptions and skip handlers once the generation is no longer
/// active. <see cref="PluginGeneration"/> implements this directly.
/// </summary>
public interface IGenerationOwnership
{
    /// <summary>Plugin that owns the generation.</summary>
    string PluginId { get; }

    /// <summary>Process-unique generation number (<see cref="GenerationId.Value"/>).</summary>
    long Generation { get; }

    /// <summary>True only while the generation is Enabled; false once draining, disabled or unloaded.</summary>
    bool IsActive { get; }
}
