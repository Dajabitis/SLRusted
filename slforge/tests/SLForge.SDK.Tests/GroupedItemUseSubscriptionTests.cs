using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;

internal static unsafe partial class Program
{
    private static void GroupedItemUseSubscriptionTests()
    {
        var scope = new PluginEventSubscriptions(
            static _ => throw new InvalidOperationException("Informational events must not schedule owner work"));
        IPluginEvents legacy = scope;
        IItemUseEventSource modern = scope;
        var interestChanges = 0;
        scope.DamageInterestChanged = () => interestChanges++;
        var callbacks = new List<string>();
        var errors = new List<Exception>();

        Check(!scope.HasItemUseSubscribers && !scope.HasHealedSubscribers, "no initial interest");
        var low = legacy.ItemUseStarted(_ => callbacks.Add("legacy-start"), priority: 1);
        var high = modern.ItemUse.Started(_ => callbacks.Add("grouped-start"), priority: 5);
        var tied = modern.ItemUse.Started(_ =>
        {
            callbacks.Add("grouped-tie");
            throw new InvalidOperationException("handler sentinel");
        }, priority: 5);
        var completed = modern.ItemUse.Completed(_ => callbacks.Add("complete"));
        var activated = modern.ItemUse.Activated(_ => callbacks.Add("activate"));
        var cancelled = modern.ItemUse.Cancelled(_ => callbacks.Add("cancel"));
        var healed = legacy.PlayerHealed(_ => callbacks.Add("heal"));

        Check(interestChanges == 7 && scope.HasItemUseSubscribers && scope.HasHealedSubscribers,
            "legacy and grouped registration publish interest synchronously");
        Check(scope.HasItemUseStartedSubscribers && scope.HasItemUseActivatedSubscribers &&
              scope.HasItemUseCompletedSubscribers && scope.HasItemUseCancelledSubscribers,
            "group interest and each phase use the actual generation channels");
        scope.DispatchItemUseStarted(new ItemUseStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.DispatchItemUseActivated(new ItemUseActivatedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.DispatchItemUseCompleted(new ItemUseCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.DispatchItemUseCancelled(new ItemUseCancelledEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.DispatchHealed(new PlayerHealedEvent(1, 2, 3, 4, 10, 90), errors.Add);
        Check(callbacks.SequenceEqual(new[] { "grouped-start", "grouped-tie", "legacy-start", "activate", "complete", "cancel", "heal" })
            && errors.Count == 1 && errors[0].Message == "handler sentinel",
            "typed phase isolation, stable priority and handler error isolation");

        high.Dispose();
        tied.Dispose();
        low.Dispose();
        activated.Dispose();
        cancelled.Dispose();
        Check(interestChanges == 12 && !scope.HasItemUseStartedSubscribers && scope.HasItemUseSubscribers &&
              scope.HasItemUseCompletedSubscribers && scope.HasHealedSubscribers,
            "leaf disposal keeps independent group and ordinary subscriptions live");
        scope.Clear();
        Check(!scope.HasItemUseSubscribers && !scope.HasHealedSubscribers,
            "generation retirement clears grouped and ordinary interest");
        scope.DispatchItemUseCompleted(new ItemUseCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.DispatchHealed(new PlayerHealedEvent(1, 2, 3, 4, 10, 90), errors.Add);
        Check(callbacks.Count == 7, "retired generation does not deliver queued notifications");
        completed.Dispose();
        healed.Dispose();

        var rejected = false;
        try { modern.ItemUse.Completed(static _ => { }); }
        catch (ObjectDisposedException) { rejected = true; }
        Check(rejected, "stale grouped facet cannot subscribe after generation retirement");
    }
}
