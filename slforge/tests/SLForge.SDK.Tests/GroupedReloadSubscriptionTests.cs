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
        var reload = events.Reload;
        using var started = reload.Started(value => observed.Add($"start:{value.Unloading}"));
        using var completed = reload.Completed(value => observed.Add($"complete:{value.Unloading}"));
        using var cancelled = reload.Cancelled(value => observed.Add($"cancel:{value.Unloading}"));
        using var item = events.ItemUse.Completed(_ => observed.Add("item-complete"));

        Check(interestChanges == 4 && scope.HasReloadSubscribers && scope.HasItemUseSubscribers
              && scope.HasReloadStartedSubscribers && scope.HasReloadCompletedSubscribers
              && scope.HasReloadCancelledSubscribers, "distinct phase and family interest");
        scope.DispatchReloadStarted(new ReloadStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId), true), static error => throw error);
        scope.DispatchReloadCompleted(new ReloadCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId), false), static error => throw error);
        scope.DispatchReloadCancelled(new ReloadCancelledEvent(1, 2, 3, 4, 5, default(ItemTypeId), true), static error => throw error);
        Check(observed.SequenceEqual(new[] { "start:True", "complete:False", "cancel:True" }),
            "exact reload and unload values without item-use cross-delivery");

        completed.Dispose();
        scope.DispatchReloadCompleted(new ReloadCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId), true), static error => throw error);
        Check(interestChanges == 5 && !scope.HasReloadCompletedSubscribers && scope.HasReloadSubscribers
              && scope.HasItemUseSubscribers && observed.Count == 3, "one leaf retires while other subscriptions stay live");

        scope.Clear();
        scope.DispatchReloadStarted(new ReloadStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId), false), static error => throw error);
        Check(!scope.HasReloadSubscribers && !scope.HasItemUseSubscribers && observed.Count == 3,
            "generation clear retires both families without late delivery");

        var rejected = false;
        try { reload.Started(static _ => { }); }
        catch (ObjectDisposedException) { rejected = true; }
        Check(rejected, "stale reload facade cannot subscribe after generation retirement");
    }
}
