using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    static void FirearmAdsEventTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected scheduling"));
        IPluginEvents events = scope;
        var life = new PlayerIncarnationIdentity(0, 15, 3, 5);
        var observed = new List<(int Handler, FirearmAdsChangedEvent Report)>();
        using var late = events.Firearm.FirearmAdsChanged(e => observed.Add((0, e)));
        using var early = events.Firearm.FirearmAdsChanged(e => observed.Add((1, e)), priority: 1);
        Check(scope.FirearmAdsChangedChannel.HasSubscribers, "ADS channel has typed subscribers");
        var aim = new FirearmAdsChangedEvent(life, 19, 40, true);
        scope.FirearmAdsChangedChannel.Dispatch(aim, error => throw error);
        Check(observed.Count == 2 && observed[0] == (1, aim) && observed[1] == (0, aim),
            "ADS priority order");
        Check(aim.Player == life && aim.Serial == 19 && aim.ItemType == 40 && aim.Aimed,
            "ADS preserves the committed life and exact weapon identity");
        early.Dispose();
        var lower = new FirearmAdsChangedEvent(life, 19, 40, false);
        scope.FirearmAdsChangedChannel.Dispatch(lower, error => throw error);
        Check(observed.Count == 3 && observed[2] == (0, lower) && !observed[2].Report.Aimed,
            "Disposed handler was removed; aim-off value preserved");
        scope.Clear();
        scope.FirearmAdsChangedChannel.Dispatch(aim, error => throw error);
        Check(observed.Count == 3 && !scope.FirearmAdsChangedChannel.HasSubscribers, "Retired scope sees no further ADS event");
    }
}
