using System;
using System.Collections.Generic;

namespace SLForge.Testing;

/// <summary>
/// Captures the argument instances delivered to an event handler so a test can check
/// invocation count, order and the exact payloads observed. It records references in
/// arrival order and does not copy or interpret them. Instances are not thread-safe.
/// </summary>
/// <typeparam name="TArgs">Reference-type event payload.</typeparam>
public sealed class HandlerRecorder<TArgs>
    where TArgs : class
{
    private readonly List<TArgs> _seen = new();

    /// <summary>Payloads in the order the handler received them.</summary>
    public IReadOnlyList<TArgs> Seen => _seen;

    /// <summary>Number of recorded invocations.</summary>
    public int Count => _seen.Count;

    /// <summary>The most recently recorded payload, or <c>null</c> before any invocation.</summary>
    public TArgs? Last => _seen.Count == 0 ? null : _seen[^1];

    /// <summary>
    /// A delegate for the production subscription APIs. It is a property rather than a
    /// method so the same recorder can be subscribed and later inspected.
    /// </summary>
    public SLForge.NextGen.Runtime.Events.EventHandler<TArgs> Handler => Record;

    /// <summary>Records one invocation.</summary>
    public void Record(TArgs args)
    {
        ArgumentNullException.ThrowIfNull(args);
        _seen.Add(args);
    }

    /// <summary>Drops all recorded invocations while keeping existing subscriptions alive.</summary>
    public void Clear() => _seen.Clear();
}
