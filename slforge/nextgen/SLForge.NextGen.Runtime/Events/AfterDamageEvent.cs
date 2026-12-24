using System;
using System.Collections.Generic;
using SLForge.NextGen.Contracts;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// Post-damage event channel. It is dispatched exactly once, synchronously, only
/// after the damage commit succeeded. Handlers receive a read-only snapshot; the
/// post event has no cancellation surface and cannot roll the commit back.
/// </summary>
/// <remarks>
/// Trusted in-process boundary: exception isolation keeps a faulty post handler
/// from aborting the already-applied commit or the remaining handlers; it is a
/// reliability mechanism, not a sandbox.
/// </remarks>
public sealed class AfterDamageEvent
{
    private readonly EventBus _bus;

    internal AfterDamageEvent(EventBus bus) => _bus = bus;

    /// <summary>
    /// Dispatches all currently active post-damage handlers in deterministic order.
    /// </summary>
    /// <param name="args">Immutable post snapshot produced from the committed state.</param>
    public AfterDamageDispatch Dispatch(AfterDamageArgs args)
    {
        ArgumentNullException.ThrowIfNull(args);
        return _bus.DispatchAfterDamage(args);
    }
}

/// <summary>Result of one <see cref="AfterDamageEvent.Dispatch"/> call.</summary>
public sealed class AfterDamageDispatch
{
    internal AfterDamageDispatch(
        IReadOnlyList<HandlerInvocation> invocations,
        IReadOnlyList<EventFault> faults,
        bool depthExceeded = false)
    {
        Invocations = invocations;
        Faults = faults;
        DepthExceeded = depthExceeded;
    }

    /// <summary>Handlers actually invoked, in dispatch order.</summary>
    public IReadOnlyList<HandlerInvocation> Invocations { get; }

    /// <summary>Isolated handler exceptions, in dispatch order.</summary>
    public IReadOnlyList<EventFault> Faults { get; }

    /// <summary>
    /// True when the per-bus reentrancy limit (<see cref="EventBus.MaxDispatchDepth"/>)
    /// was reached after the commit had already been applied. No post handler ran for
    /// this dispatch; the damage remains committed and the outcome records the
    /// truncation via <see cref="DamageOutcome.PostDispatchTruncated"/>.
    /// </summary>
    public bool DepthExceeded { get; }
}
