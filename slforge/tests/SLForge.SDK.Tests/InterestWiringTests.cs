using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private static void InterestWiringTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected owner work"));
        var received = new List<(string Observer, bool Died, bool ItemUse)>();
        scope.DamageInterestChanged = () => received.Add(("first", scope.PlayerDiedChannel.HasSubscribers, scope.ItemUse.HasSubscribers));
        var ungated = scope.Player.RoleChanged(static _ => { });
        var ordinary = scope.Player.Died(static _ => { });

        Check(received.SequenceEqual(new[] { ("first", true, false) }),
            "ungated registration stays silent; ordinary interest sees the published snapshot");

        scope.DamageInterestChanged = () => received.Add(("second", scope.PlayerDiedChannel.HasSubscribers, scope.ItemUse.HasSubscribers));
        var grouped = scope.Inventory.ItemUseStarted(static _ => { });
        ordinary.Dispose();
        ungated.Dispose();
        Check(received.SequenceEqual(new[] { ("first", true, false), ("second", true, true), ("second", false, true) }),
            "grouped and ordinary interest share the current observer without batching or notifying on ungated removal");

        scope.DamageInterestChanged = null;
        grouped.Dispose();
        Check(received.Count == 3 && !scope.ItemUse.HasSubscribers && !scope.PlayerDiedChannel.HasSubscribers,
            "detached observer stays silent while the channel still updates interest");
    }
}
