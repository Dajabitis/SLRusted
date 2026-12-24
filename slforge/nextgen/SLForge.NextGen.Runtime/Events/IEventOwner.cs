using System;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// Identity of the plugin generation that owns an event subscription.
/// A subscription is bound to one (plugin, generation) pair; the generation is
/// what makes "unload" meaningful when a plugin id is later reused for a new
/// generation. Reusing the id does not inherit old subscriptions.
/// </summary>
/// <remarks>
/// Trusted in-process boundary: is-active checking is a lifecycle / reliability
/// mechanism, not a security boundary. A plugin running in the same CoreCLR
/// process can always call arbitrary code; the runtime prevents stale handlers
/// from being invoked after unload, but it cannot stop a plugin from invoking
/// another plugin's code directly.
/// </remarks>
public interface IEventOwner
{
    /// <summary>Stable plugin identifier. Ties are broken ordinally (ascending).</summary>
    string PluginId { get; }

    /// <summary>Monotonic generation of this plugin load. Ties are broken ascending.</summary>
    long Generation { get; }

    /// <summary>
    /// False once the owner has unloaded (or its generation was retired).
    /// Dispatch skips subscriptions whose owner is no longer active.
    /// </summary>
    bool IsActive { get; }
}

/// <summary>
/// Minimal <see cref="IEventOwner"/> implementation for hosts and tests that do
/// not have a richer lifecycle token. A production host normally lets its
/// generation token implement <see cref="IEventOwner"/> directly, or wraps it
/// here and deactivates it when the generation closes.
/// </summary>
public sealed class EventOwner : IEventOwner
{
    private int _active = 1;

    /// <summary>Creates an active owner for the given plugin id and generation.</summary>
    /// <param name="pluginId">Stable plugin identifier; must be non-empty.</param>
    /// <param name="generation">Monotonic load generation; must be positive.</param>
    public EventOwner(string pluginId, long generation = 1)
    {
        if (string.IsNullOrWhiteSpace(pluginId))
        {
            throw new ArgumentException("A plugin id must be non-empty.", nameof(pluginId));
        }

        if (generation <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(generation), generation, "A plugin generation must be positive.");
        }

        PluginId = pluginId;
        Generation = generation;
    }

    /// <inheritdoc />
    public string PluginId { get; }

    /// <inheritdoc />
    public long Generation { get; }

    /// <inheritdoc />
    public bool IsActive => System.Threading.Volatile.Read(ref _active) == 1;

    /// <summary>
    /// Marks this owner as unloaded. Idempotent and safe to call from any thread.
    /// The owning bus still holds the subscription entries until
    /// <see cref="EventBus.RevokeOwner"/> or <see cref="EventSubscription.Dispose"/>
    /// runs; dispatch already skips inactive owners so a late revocation cannot
    /// resurrect a handler.
    /// </summary>
    public void Deactivate() => System.Threading.Interlocked.Exchange(ref _active, 0);

    public override string ToString() => $"{PluginId}#{Generation}";
}
