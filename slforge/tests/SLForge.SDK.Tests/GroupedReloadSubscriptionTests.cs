using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;

internal static unsafe partial class Program
{
    private static void GroupedReloadSubscriptionTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected owner work"));
        IPluginEvents events = scope;
        var observed = new List<string>();
        var interestChanges = 0;
        scope.DamageInterestChanged = () => interestChanges++;
        var reload = events.Firearm;
        using var started = reload.ReloadStarted(value => observed.Add($"start:{value.Unloading}"));
        using var completed = reload.ReloadCompleted(value => observed.Add($"complete:{value.Unloading}"));
        using var cancelled = reload.ReloadCancelled(value => observed.Add($"cancel:{value.Unloading}"));
        using var item = events.Inventory.ItemUseCompleted(_ => observed.Add("item-complete"));

        Check(interestChanges == 4 && scope.Reload.HasSubscribers && scope.ItemUse.HasSubscribers
              && scope.Reload.StartedChannel.HasSubscribers && scope.Reload.CompletedChannel.HasSubscribers
              && scope.Reload.CancelledChannel.HasSubscribers, "distinct phase and family interest");
        scope.Reload.StartedChannel.Dispatch(new ReloadStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId), true), static error => throw error);
        scope.Reload.CompletedChannel.Dispatch(new ReloadCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId), false), static error => throw error);
        scope.Reload.CancelledChannel.Dispatch(new ReloadCancelledEvent(1, 2, 3, 4, 5, default(ItemTypeId), true), static error => throw error);
        Check(observed.SequenceEqual(new[] { "start:True", "complete:False", "cancel:True" }),
            "exact reload and unload values without item-use cross-delivery");

        completed.Dispose();
        scope.Reload.CompletedChannel.Dispatch(new ReloadCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId), true), static error => throw error);
        Check(interestChanges == 5 && !scope.Reload.CompletedChannel.HasSubscribers && scope.Reload.HasSubscribers
              && scope.ItemUse.HasSubscribers && observed.Count == 3, "one leaf retires while other subscriptions stay live");

        scope.Clear();
        scope.Reload.StartedChannel.Dispatch(new ReloadStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId), false), static error => throw error);
        Check(!scope.Reload.HasSubscribers && !scope.ItemUse.HasSubscribers && observed.Count == 3,
            "generation clear retires both families without late delivery");

        var rejected = false;
        try { reload.ReloadStarted(static _ => { }); }
        catch (ObjectDisposedException) { rejected = true; }
        Check(rejected, "stale reload facade cannot subscribe after generation retirement");
    }
}
