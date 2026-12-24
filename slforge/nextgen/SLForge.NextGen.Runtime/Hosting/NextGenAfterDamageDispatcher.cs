using System;
using System.Collections.Generic;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Results;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Runtime.Hosting;

/// <summary>
/// Dispatches the NextGen <see cref="AfterDamageArgs"/> post event from the native
/// post-commit ingress. It never commits, never reads a health store and never
/// synthesizes a post event: the native side calls it only after a real commit and
/// supplies the authoritative applied amount, victim revision, killed flag and
/// damage id.
/// </summary>
/// <remarks>
/// <para>
/// <b>At most once.</b> Native emits one post callback per committed action, and this
/// dispatcher additionally drops a repeated damage id as a safety net. The guard is
/// bounded (the most recent <see cref="RecentIdCapacity"/> ids); it is not the primary
/// guarantee. A dispatch that faults in a handler is still considered consumed
/// (the commit is final) and is never retried or rolled back.
/// </para>
/// <para>
/// <b>Failure isolation.</b> Handler exceptions are isolated by the event bus and
/// reported as faults. A bus depth overflow or owner-thread violation yields a typed
/// result; it cannot alter the already-committed native state and never triggers a
/// second apply or a second dispatch.
/// </para>
/// </remarks>
public sealed class NextGenAfterDamageDispatcher
{
    /// <summary>Number of recent damage ids retained by the duplicate guard.</summary>
    public const int RecentIdCapacity = 4096;

    private readonly EventBus _bus;
    private readonly HashSet<string> _seen = new(StringComparer.Ordinal);
    private readonly Queue<string> _order = new();

    /// <summary>Creates the dispatcher over the host's existing NextGen bus.</summary>
    public NextGenAfterDamageDispatcher(EventBus bus)
    {
        _bus = bus ?? throw new ArgumentNullException(nameof(bus));
    }

    /// <summary>The bus whose <see cref="EventBus.AfterDamage"/> channel is dispatched.</summary>
    public EventBus Bus => _bus;

    /// <summary>Dispatches one native-committed post event, at most once per damage id.</summary>
    public AfterDamageDispatchResult Dispatch(AfterDamageArgs args)
    {
        ArgumentNullException.ThrowIfNull(args);
        if (!_seen.Add(args.DamageId))
        {
            return AfterDamageDispatchResult.DuplicateResult();
        }
        _order.Enqueue(args.DamageId);
        while (_order.Count > RecentIdCapacity) _seen.Remove(_order.Dequeue());

        AfterDamageDispatch report;
        try
        {
            report = _bus.AfterDamage.Dispatch(args);
        }
        catch (OwnerThreadViolationException error)
        {
            return AfterDamageDispatchResult.Failed(
                OperationStatus.Rejected,
                OperationError.Create(ErrorCode.OwnerThreadViolation, error.Message));
        }

        if (report.DepthExceeded)
        {
            return AfterDamageDispatchResult.Failed(
                OperationStatus.CallbackDepthExceeded,
                OperationError.Create(
                    ErrorCode.CallbackDepthExceeded,
                    "The NextGen AfterDamage dispatch depth limit was reached; the native commit remains final and no post handler ran."));
        }

        return AfterDamageDispatchResult.Accepted(report.Invocations.Count, report.Faults.Count);
    }
}

/// <summary>Outcome of one <see cref="NextGenAfterDamageDispatcher.Dispatch"/> call.</summary>
public sealed class AfterDamageDispatchResult
{
    private AfterDamageDispatchResult(
        bool dispatched,
        bool duplicate,
        int handlerInvocations,
        int handlerFaults,
        OperationStatus status,
        OperationError? error)
    {
        Dispatched = dispatched;
        Duplicate = duplicate;
        HandlerInvocations = handlerInvocations;
        HandlerFaults = handlerFaults;
        Status = status;
        Error = error;
    }

    /// <summary>True when this call invoked the post handlers once.</summary>
    public bool Dispatched { get; }

    /// <summary>True when the damage id had already been dispatched; no handler ran for this call.</summary>
    public bool Duplicate { get; }

    /// <summary>Post handlers invoked, including handlers that faulted.</summary>
    public int HandlerInvocations { get; }

    /// <summary>Isolated post-handler faults; the native commit remains final.</summary>
    public int HandlerFaults { get; }

    /// <summary>Typed status: Applied, Duplicate, Rejected or CallbackDepthExceeded.</summary>
    public OperationStatus Status { get; }

    /// <summary>Typed failure detail when the dispatch could not run.</summary>
    public OperationError? Error { get; }

    internal static AfterDamageDispatchResult Accepted(int invocations, int faults) =>
        new(true, false, invocations, faults, OperationStatus.Applied, null);

    internal static AfterDamageDispatchResult DuplicateResult() =>
        new(false, true, 0, 0, OperationStatus.Duplicate, null);

    internal static AfterDamageDispatchResult Failed(OperationStatus status, OperationError error) =>
        new(false, false, 0, 0, status, error);
}
