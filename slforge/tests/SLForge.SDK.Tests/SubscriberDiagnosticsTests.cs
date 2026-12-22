using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private static void SubscriberDiagnosticsTests()
    {
        var first = new CountingPlugin { Id = "sdk-a" };
        var second = new CountingPlugin { Id = "sdk-b" };
        var delivered = new List<string>();
        var report = new FirearmAdsChangedEvent(default, 1, 2, true);
        using var firstBad = first.Events.Firearm.FirearmAdsChanged(static _ => throw new InvalidOperationException("first"), 10);
        using var firstGood = first.Events.Firearm.FirearmAdsChanged(_ => delivered.Add("first"));
        using var secondBad = second.Events.Firearm.FirearmAdsChanged(static _ => throw new InvalidOperationException("second"));
        using var nested = first.Events.Server.ConnectionOpened(value =>
        {
            first.EventChannels.ConnectionClosedChannel.Publish(value);
            first.EventChannels.ConnectionOpenedChannel.Publish(value);
        });
        using var closed = first.Events.Server.ConnectionClosed(_ => delivered.Add("closed"));
        using var afterNested = first.Events.Server.ConnectionOpened(_ => delivered.Add("after nested"), -1);
        using var capture = new StringWriter();
        var previousError = Console.Error;
        try
        {
            Console.SetError(capture);
            first.EventChannels.FirearmAdsChangedChannel.Publish(report);
            second.EventChannels.FirearmAdsChangedChannel.Publish(report);
            first.Id = "sdk-renamed";
            first.EventChannels.ConnectionOpenedChannel.Publish(new ConnectionEvent(17));
        }
        finally
        {
            Console.SetError(previousError);
        }

        Check(delivered.SequenceEqual(new[] { "first", "closed", "after nested" }),
            "throwing or true recursive callbacks do not stop later subscribers; a distinct channel still delivers");
        var headers = capture.ToString().Split('\n').Select(line => line.TrimEnd('\r'))
            .Where(line => line.StartsWith("[SLForge:", StringComparison.Ordinal));
        Check(headers.SequenceEqual(new[]
        {
            "[SLForge:sdk-a] ERROR: FirearmAdsChanged handler failed: System.InvalidOperationException: first",
            "[SLForge:sdk-b] ERROR: FirearmAdsChanged handler failed: System.InvalidOperationException: second",
            "[SLForge:sdk-renamed] ERROR: ConnectionOpened handler failed: System.InvalidOperationException: Nested dispatch of the same event is not allowed",
        }), "each failure has exactly one diagnostic with the current owner and the actual event");

        var observer = new CountingPlugin();
        var outcome = new Scp914ItemOutcomeEvent(7, Scp914ItemSetting.Fine, default, ReadOnlySpan<Scp914ItemOutput>.Empty);
        var resurrection = new Scp049ResurrectionCompletedEvent(default, default);
        void Deliver()
        {
            observer.EventChannels.FirearmAdsChangedChannel.Publish(report);
            observer.EventChannels.Scp914ItemOutcomeChannel.Publish(outcome);
            observer.EventChannels.Scp049ResurrectionCompletedChannel.Publish(resurrection);
        }

        Deliver();
        long before = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 256; i++) Deliver();
        Check(GC.GetAllocatedBytesForCurrentThread() == before,
            "empty channels allocate no per-delivery exception reporters after warm-up");

        int notifications = 0;
        using var aimed = observer.Events.Firearm.FirearmAdsChanged(_ => notifications++);
        using var converted = observer.Events.Scp.Scp914ItemOutcome(_ => notifications++);
        using var revived = observer.Events.Scp.Scp049ResurrectionCompleted(_ => notifications++);
        Deliver();
        before = GC.GetAllocatedBytesForCurrentThread();
        for (int i = 0; i < 256; i++) Deliver();
        Check(GC.GetAllocatedBytesForCurrentThread() == before && notifications == 3 * 257,
            "successful subscribers consume the same payloads without per-delivery reporter allocation");
    }
}
