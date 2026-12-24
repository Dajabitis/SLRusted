using System.Globalization;
using System.Threading;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Event-bus-level tests for the pre/post damage contract. Pipeline-level tests
/// (commit, revision, epochs, commands) live in the Damage*/*Command* files; these
/// tests isolate dispatch, ordering, rollback, cancellation, unload and owner-thread
/// behaviour of <see cref="EventBus"/> itself.
/// </summary>
public sealed class EventDispatchTests
{
    private static BeforeDamageArgs NewBeforeArgs() =>
        new("dmg-event-1", new EntityId(100), new EntityId(7), 25d, "bullet");

    private static AfterDamageArgs NewAfterArgs() =>
        new("dmg-event-1", new EntityId(100), new EntityId(7), 25d, 25d, "bullet", 1, false);

    [Test("AC-PRE-06 BeforeDispatch_OrderIsPriorityThenPluginThenGenerationThenSequence")]
    public void BeforeDispatch_OrderIsPriorityThenPluginThenGenerationThenSequence()
    {
        var bus = new EventBus();
        var log = new List<string>();
        var alpha1 = new EventOwner("alpha", 1);
        var alpha2 = new EventOwner("alpha", 2);
        var beta1 = new EventOwner("beta", 1);
        var zeta1 = new EventOwner("zeta", 1);

        // Deliberately registered out of canonical order.
        bus.SubscribeBeforeDamage(beta1, _ => log.Add("beta#1"), 10, "beta-1");
        bus.SubscribeBeforeDamage(alpha2, _ => log.Add("alpha#2"), 10, "alpha-2");
        bus.SubscribeBeforeDamage(zeta1, _ => log.Add("zeta#1"), 20, "zeta-high");
        bus.SubscribeBeforeDamage(alpha1, _ => log.Add("alpha#1-first"), 10, "alpha-1-first");
        bus.SubscribeBeforeDamage(alpha1, _ => log.Add("alpha#1-second"), 10, "alpha-1-second");
        bus.SubscribeBeforeDamage(beta1, _ => log.Add("beta#1-low"), 5, "beta-low");

        var dispatch = bus.BeforeDamage.Dispatch(NewBeforeArgs());

        Assert.SequenceEqual(
            new[]
            {
                "zeta-high",
                "alpha-1-first",
                "alpha-1-second",
                "alpha-2",
                "beta-1",
                "beta-low"
            },
            dispatch.Invocations.Select(i => i.HandlerName).ToList(),
            "priority DESC, then plugin id ordinal ASC, generation ASC, subscription sequence ASC");
        Assert.SequenceEqual(
            new[] { "zeta#1", "alpha#1-first", "alpha#1-second", "alpha#2", "beta#1", "beta#1-low" },
            log,
            "handlers actually executed in the reported order");
    }

    [Test("AC-PRE-06 BeforeDispatch_OrderIsIndependentOfSubscriptionOrder")]
    public void BeforeDispatch_OrderIsIndependentOfSubscriptionOrder()
    {
        string[] Run(bool reverse)
        {
            var bus = new EventBus();
            var log = new List<string>();
            var alpha1 = new EventOwner("alpha", 1);
            var alpha2 = new EventOwner("alpha", 2);
            var beta1 = new EventOwner("beta", 1);

            var registrations = new List<Action>
            {
                () => bus.SubscribeBeforeDamage(alpha1, _ => log.Add("alpha#1"), 0, "alpha-1"),
                () => bus.SubscribeBeforeDamage(alpha2, _ => log.Add("alpha#2"), 0, "alpha-2"),
                () => bus.SubscribeBeforeDamage(beta1, _ => log.Add("beta#1"), 0, "beta-1"),
            };
            if (reverse)
            {
                registrations.Reverse();
            }

            foreach (var register in registrations)
            {
                register();
            }

            bus.BeforeDamage.Dispatch(NewBeforeArgs());
            return log.ToArray();
        }

        Assert.SequenceEqual(new[] { "alpha#1", "alpha#2", "beta#1" }, Run(false),
            "canonical order with forward registration (plugin load order)");
        Assert.SequenceEqual(new[] { "alpha#1", "alpha#2", "beta#1" }, Run(true),
            "same canonical order with reversed registration (plugin load order)");
    }

    [Test("AC-PRE-05 BeforeDispatch_ThrowingHandler_RollsBackChangesAndCancel_OthersContinue")]
    public void BeforeDispatch_ThrowingHandler_RollsBackChangesAndCancel_OthersContinue()
    {
        var bus = new EventBus();
        var faulty = new EventOwner("alpha", 1);
        var observer = new EventOwner("beta", 1);
        var observed = new List<string>();

        bus.SubscribeBeforeDamage(faulty, args =>
        {
            args.Amount = 99d;
            args.DamageType = "fire";
            args.Cancel("faulty veto");
            throw new InvalidOperationException("handler exploded");
        }, 10, "faulty");

        bus.SubscribeBeforeDamage(observer, args =>
        {
            observed.Add(FormattableString.Invariant(
                $"{args.Amount}|{args.DamageType}|{args.IsCancelled}"));
            args.Amount = 30d;
        }, 0, "observer");

        var dispatch = bus.BeforeDamage.Dispatch(NewBeforeArgs());

        Assert.SequenceEqual(new[] { "25|bullet|False" }, observed,
            "the next handler sees only the accepted baseline, never the faulting staged copy");
        Assert.Equal(30d, dispatch.Args.Amount, "later accepted modification survives");
        Assert.Equal("bullet", dispatch.Args.DamageType, "faulting type change was rolled back");
        Assert.False(dispatch.IsCancelled, "faulting cancellation was rolled back");
        Assert.Equal(2, dispatch.Invocations.Count, "both handlers were invoked");
        Assert.Equal(HandlerOutcome.Faulted, dispatch.Invocations[0].Outcome, "faulting handler is diagnosed as Faulted");
        Assert.Equal(HandlerOutcome.Completed, dispatch.Invocations[1].Outcome, "later handler still completed");
        Assert.Equal(1, dispatch.Faults.Count, "one fault is recorded");
        Assert.Equal("alpha", dispatch.Faults[0].PluginId, "fault carries the owning plugin");
        Assert.Equal("faulty", dispatch.Faults[0].HandlerName, "fault carries the handler name");
        Assert.True(dispatch.Faults[0].Exception is InvalidOperationException,
            "fault carries the original exception");
    }

    [Test("AC-PRE-02 BeforeDispatch_StickyCancel_FirstReasonWins_LaterHandlersCannotClear")]
    public void BeforeDispatch_StickyCancel_FirstReasonWins_LaterHandlersCannotClear()
    {
        var bus = new EventBus();
        var vetoer = new EventOwner("alpha", 1);
        var later = new EventOwner("beta", 1);
        var sawCancelled = false;

        bus.SubscribeBeforeDamage(vetoer, args => args.Cancel("first reason"), 10, "vetoer");
        bus.SubscribeBeforeDamage(later, args =>
        {
            sawCancelled = args.IsCancelled;
            args.IsAllowed = true; // setter true is a no-op: it never un-cancels
            args.Cancel("second reason");
        }, 0, "later");

        var dispatch = bus.BeforeDamage.Dispatch(NewBeforeArgs());

        Assert.True(sawCancelled, "later handler observes the sticky veto");
        Assert.True(dispatch.IsCancelled, "cancellation is sticky for the dispatch result");
        Assert.Equal("first reason", dispatch.Args.CancelReason, "first non-empty cancel reason wins");
        Assert.Equal(HandlerOutcome.Cancelled, dispatch.Invocations[0].Outcome, "vetoer outcome is Cancelled");
        Assert.Equal(HandlerOutcome.Completed, dispatch.Invocations[1].Outcome,
            "later handler returned normally; it neither cancelled nor un-cancelled");
        Assert.Equal(0, dispatch.Faults.Count, "no exception is involved in a veto");
    }

    [Test("AC-PRE-06 BeforeDispatch_EachHandlerInvokedExactlyOncePerDispatch")]
    public void BeforeDispatch_EachHandlerInvokedExactlyOncePerDispatch()
    {
        var bus = new EventBus();
        var counts = new Dictionary<string, int>(StringComparer.Ordinal);
        void Register(string id)
        {
            counts[id] = 0;
            bus.SubscribeBeforeDamage(new EventOwner(id, 1), _ => counts[id]++, 0, id);
        }

        Register("alpha");
        Register("beta");
        Register("gamma");

        var first = bus.BeforeDamage.Dispatch(NewBeforeArgs());
        Assert.Equal(3, first.Invocations.Count, "three handlers invoked for the first operation");
        Assert.Equal(1, counts["alpha"], "alpha delivered once");
        Assert.Equal(1, counts["beta"], "beta delivered once");
        Assert.Equal(1, counts["gamma"], "gamma delivered once");

        var second = bus.BeforeDamage.Dispatch(NewBeforeArgs());
        Assert.Equal(3, second.Invocations.Count, "three handlers invoked for the second operation");
        Assert.Equal(2, counts["alpha"], "alpha delivered once per operation");
        Assert.Equal(2, counts["beta"], "beta delivered once per operation");
        Assert.Equal(2, counts["gamma"], "gamma delivered once per operation");
    }

    [Test("AC-POST-04 AfterDispatch_HandlersRunSynchronouslyAndFaultIsIsolated")]
    public void AfterDispatch_HandlersRunSynchronouslyAndFaultIsIsolated()
    {
        var bus = new EventBus();
        var failing = new EventOwner("alpha", 1);
        var observer = new EventOwner("beta", 1);
        var calls = new List<string>();
        var handlerThreadId = -1;

        bus.SubscribeAfterDamage(failing, _ =>
        {
            calls.Add("failing");
            throw new InvalidOperationException("post handler exploded");
        }, 10, "failing");

        bus.SubscribeAfterDamage(observer, _ =>
        {
            calls.Add("observer");
            handlerThreadId = Thread.CurrentThread.ManagedThreadId;
        }, 0, "observer");

        var dispatch = bus.AfterDamage.Dispatch(NewAfterArgs());

        Assert.SequenceEqual(new[] { "failing", "observer" }, calls,
            "both post handlers ran synchronously before Dispatch returned; the fault did not stop the second");
        Assert.Equal(Thread.CurrentThread.ManagedThreadId, handlerThreadId,
            "post handlers execute on the caller's owner thread");
        Assert.Equal(2, dispatch.Invocations.Count, "both post handlers are recorded");
        Assert.Equal(HandlerOutcome.Faulted, dispatch.Invocations[0].Outcome, "failing post handler is Faulted");
        Assert.Equal(HandlerOutcome.Completed, dispatch.Invocations[1].Outcome, "later post handler completed");
        Assert.Equal(1, dispatch.Faults.Count, "the post fault is isolated and reported, not thrown");
    }

    [Test("AfterDispatch_OrderIsDeterministic_PriorityThenPluginThenGeneration")]
    public void AfterDispatch_OrderIsDeterministic_PriorityThenPluginThenGeneration()
    {
        var bus = new EventBus();
        var log = new List<string>();
        bus.SubscribeAfterDamage(new EventOwner("beta", 1), _ => log.Add("beta-1"), 0);
        bus.SubscribeAfterDamage(new EventOwner("alpha", 2), _ => log.Add("alpha-2"), 0);
        bus.SubscribeAfterDamage(new EventOwner("alpha", 1), _ => log.Add("alpha-1"), 0);
        bus.SubscribeAfterDamage(new EventOwner("zeta", 1), _ => log.Add("zeta"), 10);

        bus.AfterDamage.Dispatch(NewAfterArgs());

        Assert.SequenceEqual(new[] { "zeta", "alpha-1", "alpha-2", "beta-1" }, log,
            "post handlers use the same deterministic ordering contract as pre handlers");
    }

    [Test("Unload_DisposedSubscription_HandlerIsNotInvoked")]
    public void Unload_DisposedSubscription_HandlerIsNotInvoked()
    {
        var bus = new EventBus();
        var count = 0;
        var subscription = bus.SubscribeBeforeDamage(new EventOwner("alpha", 1), _ => count++, 0, "alpha");
        Assert.Equal(1, bus.SubscriptionCount, "subscription is live before dispose");

        subscription.Dispose();

        Assert.True(subscription.IsRevoked, "disposed subscription reports revoked");
        Assert.Equal(0, bus.SubscriptionCount, "disposed subscription is no longer counted");
        var dispatch = bus.BeforeDamage.Dispatch(NewBeforeArgs());
        Assert.Equal(0, count, "disposed handler is never invoked");
        Assert.Equal(0, dispatch.Invocations.Count, "no invocation is recorded for the removed subscription");
    }

    [Test("Unload_RevokeOwner_RemovesOnlyThatGeneration_NewGenerationSurvives")]
    public void Unload_RevokeOwner_RemovesOnlyThatGeneration_NewGenerationSurvives()
    {
        var bus = new EventBus();
        var oldGeneration = new EventOwner("alpha", 1);
        var newGeneration = new EventOwner("alpha", 2);
        var oldCalls = 0;
        var newCalls = 0;
        var oldSub = bus.SubscribeBeforeDamage(oldGeneration, _ => oldCalls++, 0, "old");
        bus.SubscribeBeforeDamage(newGeneration, _ => newCalls++, 0, "new");

        var revoked = bus.RevokeOwner(oldGeneration);

        Assert.Equal(1, revoked, "exactly the old generation's subscription is revoked");
        Assert.True(oldSub.IsRevoked, "old subscription reports revoked");
        var dispatch = bus.BeforeDamage.Dispatch(NewBeforeArgs());
        Assert.Equal(0, oldCalls, "old generation handler no longer runs");
        Assert.Equal(1, newCalls, "new generation handler still runs");
        Assert.SequenceEqual(new[] { "new" }, dispatch.Invocations.Select(i => i.HandlerName).ToList(),
            "only the new generation is invoked");
    }

    [Test("Unload_InactiveOwner_HandlerIsNotInvoked_EvenBeforeRevocation")]
    public void Unload_InactiveOwner_HandlerIsNotInvoked_EvenBeforeRevocation()
    {
        var bus = new EventBus();
        var owner = new EventOwner("alpha", 1);
        var calls = 0;
        bus.SubscribeBeforeDamage(owner, _ => calls++, 0, "alpha");

        owner.Deactivate();

        var dispatch = bus.BeforeDamage.Dispatch(NewBeforeArgs());
        Assert.False(owner.IsActive, "owner is inactive after Deactivate");
        Assert.Equal(0, calls, "inactive owner's handler is skipped even while the entry is not yet revoked");
        Assert.Equal(0, dispatch.Invocations.Count, "no invocation is recorded for the inactive owner");
    }

    [Test("Unload_NewGenerationSamePluginId_DoesNotInheritOldSubscriptions")]
    public void Unload_NewGenerationSamePluginId_DoesNotInheritOldSubscriptions()
    {
        var bus = new EventBus();
        var oldGeneration = new EventOwner("alpha", 1);
        var newGeneration = new EventOwner("alpha", 2);
        var calls = new List<string>();
        var oldSub = bus.SubscribeBeforeDamage(oldGeneration, _ => calls.Add("old"), 0, "old");
        bus.SubscribeBeforeDamage(newGeneration, _ => calls.Add("new"), 0, "new");

        oldGeneration.Deactivate();
        oldSub.Dispose();
        bus.BeforeDamage.Dispatch(NewBeforeArgs());

        Assert.SequenceEqual(new[] { "new" }, calls,
            "a reloaded plugin with the same id only runs handlers registered for its new generation");
    }

    [Test("AC-PRE-01 EventBus_WithOwnerThreadGuard_RejectsForeignThreadDispatch")]
    public void EventBus_WithOwnerThreadGuard_RejectsForeignThreadDispatch()
    {
        var guard = OwnerThreadGuard.Capture("test-owner");
        var bus = new EventBus(guard);
        var calls = 0;
        bus.SubscribeBeforeDamage(new EventOwner("alpha", 1), _ => calls++, 0, "alpha");

        Exception? observed = null;
        var thread = new Thread(() =>
        {
            try
            {
                bus.BeforeDamage.Dispatch(NewBeforeArgs());
            }
            catch (Exception exception)
            {
                observed = exception;
            }
        });
        thread.Start();
        thread.Join();

        Assert.Equal(0, calls, "foreign dispatch never reaches a handler");
        Assert.NotNull(observed, "foreign dispatch is rejected, not silently accepted");
        Assert.True(observed is OwnerThreadViolationException,
            $"foreign dispatch throws the typed owner-thread violation, got {observed?.GetType().Name ?? "<null>"}");
    }
}
