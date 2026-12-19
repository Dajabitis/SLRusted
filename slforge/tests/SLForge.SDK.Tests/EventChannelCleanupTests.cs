using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private static void EventChannelCleanupTests()
    {
        var coldNotifications = new List<bool>();
        EventChannel<int>? cold = null;
        cold = new EventChannel<int>(() => coldNotifications.Add(cold!.HasSubscribers));
        cold.Clear();
        Check(coldNotifications.SequenceEqual(new[] { false }), "empty generation clear still publishes retirement");
        var coldRejected = false;
        try { cold.Subscribe(static _ => { }, priority: 0); }
        catch (ObjectDisposedException) { coldRejected = true; }
        Check(coldRejected, "cold clear permanently retires the channel");

        var notifications = new List<bool>();
        var callbacks = new List<int>();
        EventChannel<int>? staged = null;
        staged = new EventChannel<int>(() => notifications.Add(staged!.HasSubscribers));
        IDisposable? first = null;
        first = staged.Subscribe(value =>
        {
            callbacks.Add(value);
            first!.Dispose();
        }, priority: 1);
        using var remaining = staged.Subscribe(value => callbacks.Add(-value), priority: 0);
        staged.DispatchStaged(7, static value => value,
            static (_, _) => throw new InvalidOperationException("Unexpected restore"),
            static error => throw error);
        Check(callbacks.SequenceEqual(new[] { 7, -7 }) && notifications.SequenceEqual(new[] { true, true, true }),
            "staged self-disposal publishes after removal without waiting on itself");

        staged.Clear();
        remaining.Dispose();
        staged.Dispatch(42, static error => throw error);
        Check(callbacks.SequenceEqual(new[] { 7, -7 }) && notifications.SequenceEqual(new[] { true, true, true, false }),
            "clear publishes the empty snapshot before draining and stale token disposal does not republish");
    }
}
