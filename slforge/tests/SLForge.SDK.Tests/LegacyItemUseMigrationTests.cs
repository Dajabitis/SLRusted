using SLForge.Compatibility.LegacyItemUse;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;

internal static unsafe partial class Program
{
    private static void LegacyItemUseMigrationTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected owner work"));
        IPluginEvents events = scope;
        var seen = new List<string>();
        var legacyStart = ItemUseLegacyExtensions.ItemUseStarted(events, _ => seen.Add("old-start"), priority: 1);
        using var modernStart = events.ItemUse.Started(_ => seen.Add("new-start"), priority: 2);
        using var legacyActivated = ItemUseLegacyExtensions.ItemUseActivated(events, _ => seen.Add("old-activate"));
        using var legacyCompleted = ItemUseLegacyExtensions.ItemUseCompleted(events, _ => seen.Add("old-complete"));
        using var legacyCancelled = ItemUseLegacyExtensions.ItemUseCancelled(events, _ => seen.Add("old-cancel"));

        scope.ItemUse.StartedChannel.Dispatch(new ItemUseStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), static error => throw error);
        scope.ItemUse.ActivatedChannel.Dispatch(new ItemUseActivatedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), static error => throw error);
        scope.ItemUse.CompletedChannel.Dispatch(new ItemUseCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), static error => throw error);
        scope.ItemUse.CancelledChannel.Dispatch(new ItemUseCancelledEvent(1, 2, 3, 4, 5, default(ItemTypeId)), static error => throw error);
        Check(seen.SequenceEqual(new[] { "new-start", "old-start", "old-activate", "old-complete", "old-cancel" }),
            "all four legacy extension names forward to the real typed phase channels");
        legacyStart.Dispose();
        scope.ItemUse.StartedChannel.Dispatch(new ItemUseStartedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), static error => throw error);
        Check(seen.Count == 6 && seen[^1] == "new-start", "adapter disposal uses the original SDK token");

        scope.Clear();
        scope.ItemUse.CompletedChannel.Dispatch(new ItemUseCompletedEvent(1, 2, 3, 4, 5, default(ItemTypeId)), static error => throw error);
        Check(seen.Count == 6 && !scope.ItemUse.HasSubscribers, "adapter registration retires with the same generation");

        var rejected = false;
        try { ItemUseLegacyExtensions.ItemUseCompleted(events, static _ => { }); }
        catch (ObjectDisposedException) { rejected = true; }
        Check(rejected, "migration helper cannot bypass generation retirement");
    }
}
