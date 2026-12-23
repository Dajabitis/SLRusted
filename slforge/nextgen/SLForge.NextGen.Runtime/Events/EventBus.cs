using System;
using System.Collections.Generic;
using System.Threading;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// Delegate shape for all NextGen event handlers. Handlers run synchronously on
/// the owner thread and must not block, await, or spawn unobserved work that
/// mutates the event arguments.
/// </summary>
/// <typeparam name="TArgs">The contract event-args type for the subscribed kind.</typeparam>
public delegate void EventHandler<in TArgs>(TArgs args);

/// <summary>
/// In-process event bus for the damage vertical slice. It owns handler
/// registrations by <see cref="EventKind"/> and dispatches them with:
/// <list type="bullet">
/// <item><description>Deterministic order: priority descending, then <see cref="IEventOwner.PluginId"/>
/// ordinal ascending, then generation ascending, then subscription sequence ascending.</description></item>
/// <item><description>Per-handler staged rollback for <see cref="BeforeDamageArgs"/>: a handler's
/// effects (amount, damage type, cancellation) become visible only when it returns normally.</description></item>
/// <item><description>Sticky cancellation and exception isolation.</description></item>
/// <item><description>Revocation by subscription, by owner (plugin id + generation), or by plugin id.</description></item>
/// </list>
/// </summary>
/// <remarks>
/// <para><b>Threading.</b> Dispatch is synchronous and must run on the single owner
/// thread that owns game state. Registration, revocation, and dispatch are safe to
/// call from any thread only in the sense that revocation may race with a dispatch;
/// the supported model is owner-thread mutation with revocation permitted from an
/// unload path. Supplying an <see cref="OwnerThreadGuard"/> to the constructor makes
/// dispatch assert owner-thread affinity; the damage pipeline converts the same
/// guard into a typed <c>OwnerThreadViolation</c> result before touching the bus.</para>
/// <para><b>Trusted in-process limits.</b> Handlers execute in the same CoreCLR
/// process and with the same privileges as the runtime. Exception isolation and
/// rollback protect game state and other plugins from faulty cooperative code;
/// they are not a security boundary or sandbox. A hostile plugin can terminate the
/// process or bypass these mechanisms. Isolate untrusted code out-of-process.</para>
/// </remarks>
public sealed class EventBus
{
    /// <summary>
    /// Maximum nested dispatch depth for one bus, counting both pre and post
    /// dispatch and any nested dispatch entered by a handler that re-enters the
    /// pipeline. Beyond this depth no further handler is invoked.
    /// </summary>
    public const int MaxDispatchDepth = 32;

    private readonly object _gate = new();
    private readonly List<SubscriptionEntry> _entries = new();
    private readonly OwnerThreadGuard? _ownerThread;
    private long _nextSequence;
    private int _dispatchDepth;

    /// <summary>Creates a bus. The optional guard binds dispatch to the owner thread.</summary>
    public EventBus(OwnerThreadGuard? ownerThread = null)
    {
        _ownerThread = ownerThread;
        BeforeDamage = new BeforeDamageEvent(this);
        AfterDamage = new AfterDamageEvent(this);
    }

    /// <summary>Pre-damage channel; dispatch is synchronous on the owner thread.</summary>
    public BeforeDamageEvent BeforeDamage { get; }

    /// <summary>Post-damage channel; dispatch is synchronous on the owner thread.</summary>
    public AfterDamageEvent AfterDamage { get; }

    /// <summary>
    /// Current nested dispatch depth. Zero when no dispatch is running; incremented
    /// on entry to pre and post dispatch and decremented on exit. Exposed for
    /// diagnostics and tests.
    /// </summary>
    public int DispatchDepth => Volatile.Read(ref _dispatchDepth);

    /// <summary>Number of live subscriptions across all kinds.</summary>
    public int SubscriptionCount
    {
        get
        {
            lock (_gate)
            {
                var count = 0;
                for (var i = 0; i < _entries.Count; i++)
                {
                    if (!_entries[i].Subscription.IsRevoked)
                    {
                        count++;
                    }
                }

                return count;
            }
        }
    }

    /// <summary>Registers a pre-damage handler owned by <paramref name="owner"/>.</summary>
    /// <param name="owner">Owning plugin generation; must still be active.</param>
    /// <param name="handler">Handler to invoke.</param>
    /// <param name="priority">Higher priorities run first; ties break deterministically.</param>
    /// <param name="handlerName">Optional diagnostic name.</param>
    public EventSubscription SubscribeBeforeDamage(
        IEventOwner owner,
        EventHandler<BeforeDamageArgs> handler,
        int priority = 0,
        string? handlerName = null) =>
        Subscribe(owner, EventKind.BeforeDamage, handler, priority, handlerName);

    /// <summary>Registers a post-damage handler owned by <paramref name="owner"/>.</summary>
    public EventSubscription SubscribeAfterDamage(
        IEventOwner owner,
        EventHandler<AfterDamageArgs> handler,
        int priority = 0,
        string? handlerName = null) =>
        Subscribe(owner, EventKind.AfterDamage, handler, priority, handlerName);

    /// <summary>
    /// Registers a handler for a supported event kind. The args type must match the
    /// kind (<see cref="BeforeDamageArgs"/> for <see cref="EventKind.BeforeDamage"/>,
    /// <see cref="AfterDamageArgs"/> for <see cref="EventKind.AfterDamage"/>).
    /// </summary>
    /// <exception cref="NotSupportedException">The kind has no dispatch pipeline in this runtime.</exception>
    /// <exception cref="ArgumentException">The args type does not match the kind.</exception>
    /// <exception cref="InvalidOperationException">The owner is already inactive.</exception>
    public EventSubscription Subscribe<TArgs>(
        IEventOwner owner,
        EventKind kind,
        EventHandler<TArgs> handler,
        int priority = 0,
        string? handlerName = null)
    {
        ArgumentNullException.ThrowIfNull(owner);
        ArgumentNullException.ThrowIfNull(handler);

        var expected = ArgsTypeFor(kind);
        if (expected is null)
        {
            throw new NotSupportedException(
                $"EventKind.{kind} has no dispatch pipeline in the NextGen runtime yet; only " +
                $"EventKind.BeforeDamage and EventKind.AfterDamage can be subscribed.");
        }

        if (typeof(TArgs) != expected)
        {
            throw new ArgumentException(
                $"Handler args type {typeof(TArgs).Name} does not match EventKind.{kind} " +
                $"(expected {expected.Name}).",
                nameof(handler));
        }

        if (string.IsNullOrWhiteSpace(owner.PluginId))
        {
            throw new ArgumentException("The owner's PluginId must be non-empty.", nameof(owner));
        }

        if (owner.Generation < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(owner), owner.Generation, "A generation cannot be negative.");
        }

        if (!owner.IsActive)
        {
            throw new InvalidOperationException(
                $"Cannot subscribe for inactive owner {owner.PluginId}#{owner.Generation}; " +
                "a retired generation must not register new handlers.");
        }

        EventSubscription subscription;
        lock (_gate)
        {
            var sequence = ++_nextSequence;
            subscription = new EventSubscription(this, kind, owner, priority, sequence, handlerName);
            _entries.Add(new SubscriptionEntry<TArgs>(subscription, owner, kind, priority, sequence, handler));
        }

        // Bind the registration to the owner generation so unload revokes it even if the
        // plugin never disposes the handle. Done outside the bus lock: the owner may run
        // its own locking/revocation path. A failure here must not leave a live handler
        // with no unload binding behind.
        if (owner is IEventRevocationBinding revocationBinding)
        {
            try
            {
                subscription.AttachBinding(revocationBinding.BindRevocation(subscription.RevokeFromOwner));
            }
            catch
            {
                subscription.RevokeFromOwner();
                throw;
            }
        }

        return subscription;
    }

    /// <summary>
    /// Revokes every subscription owned by the given plugin generation
    /// (matched by <see cref="IEventOwner.PluginId"/> and <see cref="IEventOwner.Generation"/>).
    /// Dispatches that already captured the entry skip it because its handle is revoked.
    /// </summary>
    /// <returns>Number of subscriptions revoked.</returns>
    public int RevokeOwner(IEventOwner owner)
    {
        ArgumentNullException.ThrowIfNull(owner);
        return RevokeWhere(entry =>
            string.Equals(entry.Owner.PluginId, owner.PluginId, StringComparison.Ordinal) &&
            entry.Owner.Generation == owner.Generation);
    }

    /// <summary>Revokes every subscription of the plugin id across all generations.</summary>
    /// <returns>Number of subscriptions revoked.</returns>
    public int RevokeAll(string pluginId)
    {
        if (string.IsNullOrWhiteSpace(pluginId))
        {
            throw new ArgumentException("A plugin id must be non-empty.", nameof(pluginId));
        }

        return RevokeWhere(entry => string.Equals(entry.Owner.PluginId, pluginId, StringComparison.Ordinal));
    }

    /// <summary>
    /// Revokes subscriptions whose owner reports <see cref="IEventOwner.IsActive"/> false.
    /// Useful as a periodic cleanup when a lifecycle token was deactivated without an
    /// explicit bus call. Dispatch already skips inactive owners, so this is optional.
    /// </summary>
    /// <returns>Number of subscriptions revoked.</returns>
    public int RevokeInactive()
    {
        var removed = new List<EventSubscription>();
        lock (_gate)
        {
            for (var i = _entries.Count - 1; i >= 0; i--)
            {
                if (!_entries[i].Owner.IsActive)
                {
                    removed.Add(_entries[i].Subscription);
                    _entries.RemoveAt(i);
                }
            }
        }

        var count = 0;
        foreach (var subscription in removed)
        {
            if (subscription.TryRevoke())
            {
                subscription.ReleaseBinding();
                count++;
            }
        }

        return count;
    }

    internal void Remove(EventSubscription subscription)
    {
        lock (_gate)
        {
            for (var i = _entries.Count - 1; i >= 0; i--)
            {
                if (ReferenceEquals(_entries[i].Subscription, subscription))
                {
                    _entries.RemoveAt(i);
                    break;
                }
            }
        }
    }

    internal BeforeDamageDispatch DispatchBeforeDamage(BeforeDamageArgs args)
    {
        _ownerThread?.Assert("BeforeDamage event dispatch");

        var depth = Interlocked.Increment(ref _dispatchDepth);
        try
        {
            if (depth > MaxDispatchDepth)
            {
                // Reentrancy guard: do not invoke any handler past the limit. The
                // caller's working args are left exactly as supplied.
                return new BeforeDamageDispatch(
                    args,
                    Array.Empty<HandlerInvocation>(),
                    Array.Empty<EventFault>(),
                    depthExceeded: true);
            }

            return DispatchBeforeDamageCore(args);
        }
        finally
        {
            Interlocked.Decrement(ref _dispatchDepth);
        }
    }

    private BeforeDamageDispatch DispatchBeforeDamageCore(BeforeDamageArgs args)
    {
        // Committed baseline: the caller's arguments are never touched mid-dispatch.
        // Each handler receives its own private staged copy. A handler's changes are
        // merged into the baseline only if it returns normally; otherwise the staged
        // copy is discarded, which rolls back every effect including a cancellation
        // the faulting handler may have requested before throwing.
        var baseline = args.Clone();
        var ordered = SnapshotOrdered(EventKind.BeforeDamage);
        var invocations = new List<HandlerInvocation>(ordered.Count);
        var faults = new List<EventFault>();

        for (var i = 0; i < ordered.Count; i++)
        {
            var entry = ordered[i];
            if (entry.Subscription.IsRevoked || !entry.Owner.IsActive)
            {
                continue;
            }

            var staged = baseline.Clone();
            var wasCancelled = baseline.IsCancelled;
            try
            {
                ((SubscriptionEntry<BeforeDamageArgs>)entry).Handler(staged);
                baseline.CopyFrom(staged);
                var outcome = !wasCancelled && baseline.IsCancelled
                    ? HandlerOutcome.Cancelled
                    : HandlerOutcome.Completed;
                invocations.Add(NewInvocation(entry, outcome));
            }
            catch (Exception exception)
            {
                // Staged rollback: the private copy is garbage; the baseline is untouched.
                faults.Add(NewFault(entry, exception));
                invocations.Add(NewInvocation(entry, HandlerOutcome.Faulted));
            }
        }

        // Publish the accepted baseline to the caller's object. CopyFrom ORs
        // cancellation, so a cancellation already present on the caller cannot be
        // cleared here; a cancellation accepted from a handler becomes sticky.
        args.CopyFrom(baseline);

        return new BeforeDamageDispatch(args, invocations, faults);
    }

    internal AfterDamageDispatch DispatchAfterDamage(AfterDamageArgs args)
    {
        _ownerThread?.Assert("AfterDamage event dispatch");

        var depth = Interlocked.Increment(ref _dispatchDepth);
        try
        {
            if (depth > MaxDispatchDepth)
            {
                // Reentrancy guard: the commit is already applied, so the dispatch is
                // truncated (no handler runs) and the caller reports the truncation.
                return new AfterDamageDispatch(
                    Array.Empty<HandlerInvocation>(),
                    Array.Empty<EventFault>(),
                    depthExceeded: true);
            }

            return DispatchAfterDamageCore(args);
        }
        finally
        {
            Interlocked.Decrement(ref _dispatchDepth);
        }
    }

    private AfterDamageDispatch DispatchAfterDamageCore(AfterDamageArgs args)
    {
        var ordered = SnapshotOrdered(EventKind.AfterDamage);
        var invocations = new List<HandlerInvocation>(ordered.Count);
        var faults = new List<EventFault>();

        for (var i = 0; i < ordered.Count; i++)
        {
            var entry = ordered[i];
            if (entry.Subscription.IsRevoked || !entry.Owner.IsActive)
            {
                continue;
            }

            try
            {
                ((SubscriptionEntry<AfterDamageArgs>)entry).Handler(args);
                invocations.Add(NewInvocation(entry, HandlerOutcome.Completed));
            }
            catch (Exception exception)
            {
                // Post handlers cannot undo an applied commit; isolate and continue.
                faults.Add(NewFault(entry, exception));
                invocations.Add(NewInvocation(entry, HandlerOutcome.Faulted));
            }
        }

        return new AfterDamageDispatch(invocations, faults);
    }

    private int RevokeWhere(Func<SubscriptionEntry, bool> predicate)
    {
        var removed = new List<EventSubscription>();
        lock (_gate)
        {
            for (var i = _entries.Count - 1; i >= 0; i--)
            {
                if (predicate(_entries[i]))
                {
                    removed.Add(_entries[i].Subscription);
                    _entries.RemoveAt(i);
                }
            }
        }

        var count = 0;
        foreach (var subscription in removed)
        {
            if (subscription.TryRevoke())
            {
                subscription.ReleaseBinding();
                count++;
            }
        }

        return count;
    }

    private List<SubscriptionEntry> SnapshotOrdered(EventKind kind)
    {
        List<SubscriptionEntry> snapshot;
        lock (_gate)
        {
            snapshot = new List<SubscriptionEntry>();
            for (var i = 0; i < _entries.Count; i++)
            {
                if (_entries[i].Kind == kind)
                {
                    snapshot.Add(_entries[i]);
                }
            }
        }

        snapshot.Sort(CompareEntries);
        return snapshot;
    }

    private static HandlerInvocation NewInvocation(SubscriptionEntry entry, HandlerOutcome outcome) =>
        new(
            entry.Kind,
            entry.Owner.PluginId,
            entry.Owner.Generation,
            entry.Priority,
            entry.Sequence,
            entry.Subscription.HandlerName,
            outcome);

    private static EventFault NewFault(SubscriptionEntry entry, Exception exception) =>
        new(
            entry.Kind,
            entry.Owner.PluginId,
            entry.Owner.Generation,
            entry.Priority,
            entry.Sequence,
            entry.Subscription.HandlerName,
            exception);

    /// <summary>
    /// Deterministic total order:
    /// priority descending, plugin id ordinal ascending, generation ascending,
    /// subscription sequence ascending. Sequence is unique per bus, so the order is
    /// total even when all earlier keys tie.
    /// </summary>
    private static int CompareEntries(SubscriptionEntry left, SubscriptionEntry right)
    {
        var result = right.Priority.CompareTo(left.Priority);
        if (result != 0)
        {
            return result;
        }

        result = string.CompareOrdinal(left.Owner.PluginId, right.Owner.PluginId);
        if (result != 0)
        {
            return result;
        }

        result = left.Owner.Generation.CompareTo(right.Owner.Generation);
        if (result != 0)
        {
            return result;
        }

        return left.Sequence.CompareTo(right.Sequence);
    }

    private static Type? ArgsTypeFor(EventKind kind) =>
        kind switch
        {
            EventKind.BeforeDamage => typeof(BeforeDamageArgs),
            EventKind.AfterDamage => typeof(AfterDamageArgs),
            _ => null
        };

    private abstract class SubscriptionEntry
    {
        protected SubscriptionEntry(
            EventSubscription subscription,
            IEventOwner owner,
            EventKind kind,
            int priority,
            long sequence)
        {
            Subscription = subscription;
            Owner = owner;
            Kind = kind;
            Priority = priority;
            Sequence = sequence;
        }

        public EventSubscription Subscription { get; }

        public IEventOwner Owner { get; }

        public EventKind Kind { get; }

        public int Priority { get; }

        public long Sequence { get; }
    }

    private sealed class SubscriptionEntry<TArgs> : SubscriptionEntry
    {
        public SubscriptionEntry(
            EventSubscription subscription,
            IEventOwner owner,
            EventKind kind,
            int priority,
            long sequence,
            EventHandler<TArgs> handler)
            : base(subscription, owner, kind, priority, sequence)
        {
            Handler = handler;
        }

        public EventHandler<TArgs> Handler { get; }
    }
}
