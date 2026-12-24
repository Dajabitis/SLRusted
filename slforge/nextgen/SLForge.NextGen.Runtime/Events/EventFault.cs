using System;
using SLForge.NextGen.Contracts;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>How a single handler invocation finished.</summary>
public enum HandlerOutcome
{
    /// <summary>The handler returned normally without newly cancelling the event.</summary>
    Completed = 0,

    /// <summary>The handler returned normally and cancelled the event (sticky).</summary>
    Cancelled = 1,

    /// <summary>The handler threw. Its staged changes were rolled back (pre-event) and the exception was isolated.</summary>
    Faulted = 2
}

/// <summary>
/// A record of one event handler invocation in the exact order it was dispatched.
/// It is diagnostic data only; it cannot be used to cancel or rewrite an event.
/// </summary>
public sealed class HandlerInvocation
{
    internal HandlerInvocation(
        EventKind kind,
        string pluginId,
        long generation,
        int priority,
        long sequence,
        string? handlerName,
        HandlerOutcome outcome)
    {
        Kind = kind;
        PluginId = pluginId;
        Generation = generation;
        Priority = priority;
        Sequence = sequence;
        HandlerName = handlerName;
        Outcome = outcome;
    }

    /// <summary>Event kind that was dispatched.</summary>
    public EventKind Kind { get; }

    /// <summary>Plugin that owns the handler.</summary>
    public string PluginId { get; }

    /// <summary>Plugin generation that owned the handler.</summary>
    public long Generation { get; }

    /// <summary>Configured handler priority.</summary>
    public int Priority { get; }

    /// <summary>Subscription sequence within the bus (monotonic).</summary>
    public long Sequence { get; }

    /// <summary>Optional handler name supplied at subscription time.</summary>
    public string? HandlerName { get; }

    /// <summary>Outcome of the invocation.</summary>
    public HandlerOutcome Outcome { get; }
}

/// <summary>
/// A handler exception that was isolated by the dispatcher. The dispatcher never
/// lets a handler exception escape into the game loop; it records it here and
/// continues with the remaining handlers.
/// </summary>
/// <remarks>
/// Trusted in-process boundary: exception isolation protects game state and other
/// plugins from a misbehaving handler, but it is a reliability mechanism, not a
/// sandbox. A plugin can still terminate the process or corrupt memory inside the
/// same CoreCLR process; untrusted plugins must be isolated out-of-process.
/// </remarks>
public sealed class EventFault
{
    internal EventFault(
        EventKind kind,
        string pluginId,
        long generation,
        int priority,
        long sequence,
        string? handlerName,
        Exception exception)
    {
        Kind = kind;
        PluginId = pluginId;
        Generation = generation;
        Priority = priority;
        Sequence = sequence;
        HandlerName = handlerName;
        Exception = exception;
    }

    /// <summary>Event kind whose handler faulted.</summary>
    public EventKind Kind { get; }

    /// <summary>Plugin that owns the faulted handler.</summary>
    public string PluginId { get; }

    /// <summary>Plugin generation that owned the faulted handler.</summary>
    public long Generation { get; }

    /// <summary>Configured handler priority.</summary>
    public int Priority { get; }

    /// <summary>Subscription sequence within the bus (monotonic).</summary>
    public long Sequence { get; }

    /// <summary>Optional handler name supplied at subscription time.</summary>
    public string? HandlerName { get; }

    /// <summary>The isolated exception.</summary>
    public Exception Exception { get; }

    /// <summary>Short diagnostic summary of the fault.</summary>
    public string Describe() =>
        $"{Kind}: handler '{HandlerName ?? "<unnamed>"}' owned by {PluginId}#{Generation} threw " +
        $"{Exception.GetType().Name}: {Exception.Message}";
}
