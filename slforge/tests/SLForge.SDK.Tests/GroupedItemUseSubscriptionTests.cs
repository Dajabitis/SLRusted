using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;

internal static unsafe partial class Program
{
    private static void GroupedItemUseSubscriptionTests()
    {
        var scope = new PluginEventSubscriptions(
            static _ => throw new InvalidOperationException("Informational events must not schedule owner work"));
        IPluginEvents events = scope;
        var interestChanges = 0;
        scope.DamageInterestChanged = () => interestChanges++;
        var callbacks = new List<string>();
        var errors = new List<Exception>();

        Check(!scope.ItemUse.HasSubscribers && !scope.PlayerHealedChannel.HasSubscribers, "no initial interest");
        var low = events.Inventory.ItemUseStarted(_ => callbacks.Add("ordinary-start"), priority: 1);
        var high = events.Inventory.ItemUseStarted(_ => callbacks.Add("grouped-start"), priority: 5);
        var tied = events.Inventory.ItemUseStarted(_ =>
        {
            callbacks.Add("grouped-tie");
            throw new InvalidOperationException("handler sentinel");
        }, priority: 5);
        var completed = events.Inventory.ItemUseCompleted(_ => callbacks.Add("complete"));
        var activated = events.Inventory.ItemUseActivated(_ => callbacks.Add("activate"));
        var cancelled = events.Inventory.ItemUseCancelled(_ => callbacks.Add("cancel"));
        var healed = events.Player.Healed(_ => callbacks.Add("heal"));

        Check(interestChanges == 7 && scope.ItemUse.HasSubscribers && scope.PlayerHealedChannel.HasSubscribers,
            "grouped registration and ordinary notification publish interest synchronously");
        Check(scope.ItemUse.StartedChannel.HasSubscribers && scope.ItemUse.ActivatedChannel.HasSubscribers &&
              scope.ItemUse.CompletedChannel.HasSubscribers && scope.ItemUse.CancelledChannel.HasSubscribers,
            "group interest and each phase use the actual generation channels");
        scope.ItemUse.StartedChannel.Dispatch(new ItemUseStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.ItemUse.ActivatedChannel.Dispatch(new ItemUseActivatedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.ItemUse.CompletedChannel.Dispatch(new ItemUseCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.ItemUse.CancelledChannel.Dispatch(new ItemUseCancelledEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.PlayerHealedChannel.Dispatch(new PlayerHealedEvent(1, 2, 3, 4, 10, 90), errors.Add);
        Check(callbacks.SequenceEqual(new[] { "grouped-start", "grouped-tie", "ordinary-start", "activate", "complete", "cancel", "heal" })
            && errors.Count == 1 && errors[0].Message == "handler sentinel",
            "typed phase isolation, stable priority and handler error isolation");

        high.Dispose();
        tied.Dispose();
        low.Dispose();
        activated.Dispose();
        cancelled.Dispose();
        Check(interestChanges == 12 && !scope.ItemUse.StartedChannel.HasSubscribers && scope.ItemUse.HasSubscribers &&
              scope.ItemUse.CompletedChannel.HasSubscribers && scope.PlayerHealedChannel.HasSubscribers,
            "leaf disposal keeps independent group and ordinary subscriptions live");
        scope.Clear();
        Check(!scope.ItemUse.HasSubscribers && !scope.PlayerHealedChannel.HasSubscribers,
            "generation retirement clears grouped and ordinary interest");
        scope.ItemUse.CompletedChannel.Dispatch(new ItemUseCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), errors.Add);
        scope.PlayerHealedChannel.Dispatch(new PlayerHealedEvent(1, 2, 3, 4, 10, 90), errors.Add);
        Check(callbacks.Count == 7, "retired generation does not deliver queued notifications");
        completed.Dispose();
        healed.Dispose();

        var rejected = false;
        try { events.Inventory.ItemUseCompleted(static _ => { }); }
        catch (ObjectDisposedException) { rejected = true; }
        Check(rejected, "stale grouped facet cannot subscribe after generation retirement");
    }
}
