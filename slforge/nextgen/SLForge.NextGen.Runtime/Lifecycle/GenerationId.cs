using System;
using System.Threading;

namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>
/// Stable, process-unique identity of one plugin generation. The id is a
/// (plugin id, monotonically increasing generation number) pair; it never
/// changes for the lifetime of the generation and is never reused.
/// </summary>
public readonly record struct GenerationId
{
    /// <summary>Value used by the default instance and by "no generation".</summary>
    public const long None = 0;

    private static long _sequence;

    public GenerationId(string pluginId, long value)
    {
        if (string.IsNullOrWhiteSpace(pluginId))
        {
            throw new ArgumentException("A generation id requires a non-empty plugin id.", nameof(pluginId));
        }

        if (value <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(value), value, "A generation value must be positive.");
        }

        PluginId = pluginId;
        Value = value;
    }

    /// <summary>Plugin that owns the generation.</summary>
    public string PluginId { get; }

    /// <summary>Process-unique generation number. Zero for the uninitialised value.</summary>
    public long Value { get; }

    /// <summary>True for the default (no generation) value.</summary>
    public bool IsNone => Value == 0;

    /// <summary>Allocates the next never-reused id for a plugin.</summary>
    public static GenerationId New(string pluginId)
    {
        if (string.IsNullOrWhiteSpace(pluginId))
        {
            throw new ArgumentException("A generation id requires a non-empty plugin id.", nameof(pluginId));
        }

        return new GenerationId(pluginId, Interlocked.Increment(ref _sequence));
    }

    /// <summary>Creates an id with an explicit value, for tests or for serialisation round-trips.</summary>
    public static GenerationId FromValue(string pluginId, long value) => new(pluginId, value);

    /// <summary>True when both ids name the same plugin and generation value.</summary>
    public bool Matches(GenerationId other) => !IsNone && Value == other.Value && string.Equals(PluginId, other.PluginId, StringComparison.Ordinal);

    public override string ToString() => IsNone ? "none" : $"{PluginId}#{Value}";
}
