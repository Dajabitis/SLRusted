using System;
using System.Collections.Generic;
using SLForge.NextGen.Contracts;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// Pre-damage event channel. Handlers observe a mutable working copy of
/// <see cref="BeforeDamageArgs"/> and may adjust the amount and/or cancel. The
/// event is dispatched synchronously on the owner thread.
/// </summary>
/// <remarks>
/// Trusted in-process boundary: handlers run in the same CoreCLR process with the
/// same privileges as the runtime. Exception isolation and staged rollback are
/// reliability guarantees for cooperative plugins; they are not a sandbox and
/// cannot contain a malicious plugin.
/// </remarks>
public sealed class BeforeDamageEvent
{
    private readonly EventBus _bus;

    internal BeforeDamageEvent(EventBus bus) => _bus = bus;

    /// <summary>
    /// Dispatches all currently active pre-damage handlers in deterministic order.
    /// </summary>
    /// <param name="args">Working arguments; mutated in place as handlers accept changes.</param>
    /// <returns>
    /// The dispatch report. On return <see cref="BeforeDamageDispatch.Args"/> is the
    /// final working state; if any handler cancelled it, cancellation is sticky and
    /// no later handler can clear it.
    /// </returns>
    public BeforeDamageDispatch Dispatch(BeforeDamageArgs args)
    {
        ArgumentNullException.ThrowIfNull(args);
        return _bus.DispatchBeforeDamage(args);
    }
}

/// <summary>Result of one <see cref="BeforeDamageEvent.Dispatch"/> call.</summary>
public sealed class BeforeDamageDispatch
{
    internal BeforeDamageDispatch(
        BeforeDamageArgs args,
        IReadOnlyList<HandlerInvocation> invocations,
        IReadOnlyList<EventFault> faults,
        bool depthExceeded = false)
    {
        Args = args;
        Invocations = invocations;
        Faults = faults;
        DepthExceeded = depthExceeded;
    }

    /// <summary>Final working arguments after every accepted handler effect.</summary>
    public BeforeDamageArgs Args { get; }

    /// <summary>True when the event was cancelled (sticky); the pipeline must not commit.</summary>
    public bool IsCancelled => Args.IsCancelled;

    /// <summary>Handlers actually invoked, in dispatch order.</summary>
    public IReadOnlyList<HandlerInvocation> Invocations { get; }

    /// <summary>Isolated handler exceptions, in dispatch order.</summary>
    public IReadOnlyList<EventFault> Faults { get; }

    /// <summary>
    /// True when the per-bus reentrancy limit (<see cref="EventBus.MaxDispatchDepth"/>)
    /// was reached, so no handler was invoked and the arguments were left untouched.
    /// This is a typed, non-throwing signal; the damage pipeline converts it into a
    /// failed operation result and never commits on a truncated pre-dispatch.
    /// </summary>
    public bool DepthExceeded { get; }
}
