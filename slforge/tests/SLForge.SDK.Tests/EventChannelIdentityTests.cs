using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    // Opt-in regression probes. The current implementation is expected to
    // fail these cases; do not make a pending semantics decision a default
    // suite expectation.
    private static void EventChannelIdentityNestingTest()
    {
        var owner = new CountingPlugin { Id = "sdk-channel-owner" };
        var neighbor = new CountingPlugin { Id = "sdk-channel-neighbor" };
        var delivered = new List<string>();
        IDisposable? localClose = null;
        localClose = owner.Events.Server.ConnectionClosed(value =>
        {
            delivered.Add($"closed;{value.ConnectionId}");
            localClose!.Dispose();
            // The outer open channel is still active, so A -> B -> A
            // must diagnose true recursion, not start a second open.
            owner.EventChannels.ConnectionOpenedChannel.Publish(value);
        });
        using var remoteOpen = neighbor.Events.Server.ConnectionOpened(value =>
            delivered.Add($"other-owner;{value.ConnectionId}"));
        using var open = owner.Events.Server.ConnectionOpened(value =>
        {
            delivered.Add($"opened;{value.ConnectionId}");
            owner.EventChannels.ConnectionClosedChannel.Publish(value);
            neighbor.EventChannels.ConnectionOpenedChannel.Publish(value);
            delivered.Add("after nested");
        });
        using var capture = new StringWriter();
        var previousError = Console.Error;
        try
        {
            Console.SetError(capture);
            owner.EventChannels.ConnectionOpenedChannel.Publish(new ConnectionEvent(17));
            owner.EventChannels.ConnectionClosedChannel.Publish(new ConnectionEvent(19));
        }
        finally { Console.SetError(previousError); }

        Check(delivered.SequenceEqual(new[]
            { "opened;17", "closed;17", "other-owner;17", "after nested" }),
            "distinct ConnectionEvent channels nest once, self-dispose takes effect, and a channel on the stack does not recurse");
        var headers = capture.ToString().Split('\n').Select(line => line.TrimEnd('\r'))
            .Where(line => line.StartsWith("[SLForge:", StringComparison.Ordinal));
        var diagnostic = headers.Single();
        Check(diagnostic.StartsWith("[SLForge:sdk-channel-owner] ERROR: ConnectionOpened handler failed: System.InvalidOperationException:", StringComparison.Ordinal),
            "only actual same-instance recursion is diagnosed against the correct owner/channel");
    }

    private static void EventChannelIdentityDrainTest()
    {
        using var entered = new ManualResetEventSlim();
        using var unpublished = new ManualResetEventSlim();
        using var release = new ManualResetEventSlim();
        var a = new EventChannel<int>();
        EventChannel<int>? b = null;
        b = new EventChannel<int>(() =>
        {
            if (!b!.HasSubscribers) unpublished.Set();
        });
        int entries = 0;
        using var target = b.Subscribe(_ =>
        {
            Interlocked.Increment(ref entries);
            entered.Set();
            if (!release.Wait(TimeSpan.FromSeconds(8)))
                throw new TimeoutException("Timed out waiting for the test to release the target callback");
        }, 0);
        using var disposer = a.Subscribe(_ => target.Dispose(), 0);

        static Task Run(Action action) => Task.Factory.StartNew(action,
            CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
        var dispatch = Run(() => b!.Dispatch(1, static e => throw e));
        Task? removal = null;
        bool returnedBeforeRelease = false;
        try
        {
            Check(entered.Wait(TimeSpan.FromSeconds(4)), "target callback did not enter");
            // Only A is dispatching on the disposing thread. B is in flight on
            // the other thread and must not be mistaken for self-disposal.
            removal = Run(() => a.Dispatch(1, static e => throw e));
            Check(unpublished.Wait(TimeSpan.FromSeconds(4)), "target removal did not publish");
            returnedBeforeRelease = removal.Wait(TimeSpan.FromSeconds(1));
        }
        finally
        {
            release.Set();
            dispatch.WaitAsync(TimeSpan.FromSeconds(4)).GetAwaiter().GetResult();
            removal?.WaitAsync(TimeSpan.FromSeconds(4)).GetAwaiter().GetResult();
        }

        Check(!returnedBeforeRelease,
            "a different channel's in-flight callback must drain before token disposal returns");
        b.Dispatch(2, static e => throw e);
        Check(entries == 1, "disposed token must not start another callback");
    }
}
