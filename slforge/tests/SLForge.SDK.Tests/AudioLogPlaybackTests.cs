using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    static void AudioLogPlaybackTests()
    {
        var plugin = new CountingPlugin();
        var report = new AudioLogPlaybackStartedEvent(71);
        var calls = new List<string>();
        Check(!plugin.EventChannels.AudioLogPlaybackStartedChannel.HasSubscribers, "no initial audio log interest");
        using var first = plugin.Events.Facility.AudioLogPlaybackStarted(e => calls.Add($"low:{e.AudioLogNetId}"));
        using var second = plugin.Events.Facility.AudioLogPlaybackStarted(e => calls.Add($"high:{e.AudioLogNetId}"), priority: 2);
        Check(plugin.EventChannels.AudioLogPlaybackStartedChannel.HasSubscribers, "audio log typed interest");
        plugin.EventChannels.AudioLogPlaybackStartedChannel.Publish(report);
        Check(calls.SequenceEqual(["high:71", "low:71"]), "audio log callback priority and payload");
        calls.Clear();
        second.Dispose();
        plugin.EventChannels.AudioLogPlaybackStartedChannel.Publish(report);
        Check(calls.SequenceEqual(["low:71"]), "disposed audio log subscription is not called");
        calls.Clear();
        plugin.ClearEventSubscriptions();
        plugin.EventChannels.AudioLogPlaybackStartedChannel.Publish(report);
        Check(calls.Count == 0 && !plugin.EventChannels.AudioLogPlaybackStartedChannel.HasSubscribers,
            "audio log subscription dies with the plugin generation");
        Expect<ObjectDisposedException>(() => plugin.Events.Facility.AudioLogPlaybackStarted(_ => { }));
        Expect<ArgumentOutOfRangeException>(() => new AudioLogPlaybackStartedEvent(0));
    }
}
