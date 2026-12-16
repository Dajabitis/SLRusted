using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    static void AudioLogPlaybackTests()
    {
        var plugin = new CountingPlugin();
        var report = new AudioLogPlaybackStartedEvent(71);
        var calls = new List<string>();
        Check(!plugin.HasAudioLogPlaybackStartedSubscribers, "no initial audio log interest");
        using var first = plugin.Events.AudioLogPlaybackStarted(e => calls.Add($"low:{e.AudioLogNetId}"));
        using var second = plugin.Events.AudioLogPlaybackStarted(e => calls.Add($"high:{e.AudioLogNetId}"), priority: 2);
        Check(plugin.HasAudioLogPlaybackStartedSubscribers, "audio log typed interest");
        plugin.DispatchAudioLogPlaybackStartedTyped(report);
        Check(calls.SequenceEqual(["high:71", "low:71"]), "audio log callback priority and payload");
        calls.Clear();
        second.Dispose();
        plugin.DispatchAudioLogPlaybackStartedTyped(report);
        Check(calls.SequenceEqual(["low:71"]), "disposed audio log subscription is not called");
        calls.Clear();
        plugin.ClearEventSubscriptions();
        plugin.DispatchAudioLogPlaybackStartedTyped(report);
        Check(calls.Count == 0 && !plugin.HasAudioLogPlaybackStartedSubscribers,
            "audio log subscription dies with the plugin generation");
        Expect<ObjectDisposedException>(() => plugin.Events.AudioLogPlaybackStarted(_ => { }));
        Expect<ArgumentOutOfRangeException>(() => new AudioLogPlaybackStartedEvent(0));
    }
}
