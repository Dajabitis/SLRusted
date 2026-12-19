using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private readonly record struct NotificationProbe(int Value);

    private static void DeclaredNotificationTests()
    {
        NamedNotificationsShareChannels();
        NewNotificationsBelongToTheirGeneration();
    }

    private static void NamedNotificationsShareChannels()
    {
        var plugin = new CountingPlugin();
        var seen = new List<string>();
        var interestChanges = 0;
        plugin.DamageInterestChanged += () => interestChanges++;

        using var namedOpened = plugin.Events.ConnectionOpened(value => seen.Add($"named-open:{value.ConnectionId}"));
        using var typedOpened = plugin.Events.Subscribe(PluginNotifications.ConnectionOpened,
            value => seen.Add($"typed-open:{value.ConnectionId}"), priority: 5);
        using var closed = plugin.Events.Subscribe(PluginNotifications.ConnectionClosed,
            value => seen.Add($"typed-close:{value.ConnectionId}"));
        using var shot = plugin.Events.Subscribe(PluginNotifications.ShotFired,
            value => seen.Add($"typed-shot:{value.Serial}"));
        Check(plugin.HasConnectionOpenedSubscribers && plugin.HasConnectionClosedSubscribers &&
            plugin.HasShotFiredSubscribers && interestChanges == 1, "keys reuse named interest and silent connections stay silent");

        plugin.DispatchConnectionOpenedTyped(new ConnectionEvent(17));
        plugin.DispatchConnectionClosedTyped(new ConnectionEvent(24));
        plugin.DispatchShotFiredTyped(new ShotFiredEvent(1, 2, 3, 4, 42, default, default, 1));
        Check(seen.SequenceEqual(new[] { "typed-open:17", "named-open:17", "typed-close:24", "typed-shot:42" }),
            "named and keyed registration share priority order without crossing equal-payload events");

        typedOpened.Dispose();
        shot.Dispose();
        plugin.DispatchConnectionOpenedTyped(new ConnectionEvent(29));
        Check(seen.Count == 5 && seen[^1] == "named-open:29" && interestChanges == 2 &&
            plugin.HasConnectionOpenedSubscribers && !plugin.HasShotFiredSubscribers,
            "keyed disposal changes only its own registration and preserves named subscribers");
        plugin.ClearEventSubscriptions();
    }

    private static void NewNotificationsBelongToTheirGeneration()
    {
        var signal = PluginNotifications.Declare<NotificationProbe>();
        var otherSignal = PluginNotifications.Declare<NotificationProbe>(publishesInterest: false);
        var unused = PluginNotifications.Declare<NotificationProbe>();
        var plugin = new CountingPlugin();
        var neighbor = new CountingPlugin();
        var seen = new List<int>();
        var errors = new List<Exception>();
        var published = new List<bool>();
        var retiring = false;
        var attemptedDuringRetirement = false;
        var blockedDuringRetirement = false;
        plugin.DamageInterestChanged += () =>
        {
            published.Add(plugin.FindNotificationChannel(signal)?.HasSubscribers == true);
            if (!retiring || attemptedDuringRetirement) return;
            attemptedDuringRetirement = true;
            try { using var unexpected = plugin.Events.Subscribe(unused, static _ => { }); }
            catch (ObjectDisposedException) { blockedDuringRetirement = true; }
        };

        Check(plugin.FindNotificationChannel(signal) is null && plugin.FindNotificationChannel(otherSignal) is null &&
            neighbor.FindNotificationChannel(signal) is null, "unobserved new notifications do not allocate channels");
        using var throwing = plugin.Events.Subscribe(signal, value =>
        {
            seen.Add(value.Value);
            throw new InvalidOperationException("declared handler sentinel");
        }, priority: 1);
        using var remaining = plugin.Events.Subscribe(signal, value => seen.Add(-value.Value));
        using var separate = plugin.Events.Subscribe(otherSignal, value => seen.Add(10 * value.Value));
        using var neighborToken = neighbor.Events.Subscribe(signal, value => seen.Add(100 * value.Value));

        var channel = plugin.FindNotificationChannel(signal)!;
        var otherChannel = plugin.FindNotificationChannel(otherSignal)!;
        var neighborChannel = neighbor.FindNotificationChannel(signal)!;
        Check(!ReferenceEquals(channel, otherChannel) && !ReferenceEquals(channel, neighborChannel) &&
            published.SequenceEqual(new[] { true, true }), "a new typed key is local to both event and generation");

        channel.Dispatch(new NotificationProbe(3), errors.Add);
        otherChannel.Dispatch(new NotificationProbe(7), errors.Add);
        Check(seen.SequenceEqual(new[] { 3, -3, 70 }) && errors.Count == 1 &&
            errors[0].Message == "declared handler sentinel", "new notifications keep typed delivery, priority, and exception isolation");

        retiring = true;
        plugin.ClearEventSubscriptions();
        channel.Dispatch(new NotificationProbe(5), errors.Add);
        otherChannel.Dispatch(new NotificationProbe(5), errors.Add);
        neighborChannel.Dispatch(new NotificationProbe(2), errors.Add);
        Check(seen.SequenceEqual(new[] { 3, -3, 70, 200 }) && errors.Count == 1 && !published[^1],
            "retirement drains new channels without touching the neighboring generation");
        Expect<ObjectDisposedException>(() => plugin.Events.Subscribe(signal, static _ => { }));
        Expect<ObjectDisposedException>(() => plugin.Events.Subscribe(unused, static _ => { }));
        Check(blockedDuringRetirement && plugin.FindNotificationChannel(unused) is null && neighborChannel.HasSubscribers,
            "retirement refuses unbound registration both during and after cleanup");
        neighbor.ClearEventSubscriptions();
    }
}
