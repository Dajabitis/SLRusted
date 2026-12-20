using Example;
using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private readonly record struct NotificationProbe(int Value);

    private static void DeclaredNotificationTests()
    {
        NewNotificationsBelongToTheirGeneration();
        NamedNotificationsShareChannels();
        GameProducerAndNamedSubscriptionsShareAds();
        PlayerHealedSharesOneChannel();
        ItemPickedUpSharesOneChannel();
        ItemDroppedSharesOneChannel();
        ExamplePluginReleasesOnlyItsGeneration();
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

    private static void PlayerHealedSharesOneChannel()
    {
        var current = new CountingPlugin();
        var neighbor = new CountingPlugin();
        var key = PluginNotifications.PlayerHealed;
        var seen = new List<(string Registration, PlayerHealedEvent Event)>();
        var interest = new List<bool>();
        var healed = new PlayerHealedEvent(17, 24, 42, 3, 10, 70);
        current.DamageInterestChanged += () => interest.Add(current.HasHealedSubscribers);

        Check(!current.HasHealedSubscribers && !current.HasSubscribers(key),
            "Healed has no native interest before an SDK subscription");

        // Start with a keyed subscription alone so a named registration cannot mask missing native interest.
        using var high = current.Events.Subscribe(key, value => seen.Add(("key-first", value)), priority: 5);
        Check(current.HasHealedSubscribers && current.HasSubscribers(key) && interest.SequenceEqual(new[] { true }),
            "a keyed-only Healed subscription publishes the same interest as a named subscription");

        using var named = current.Events.PlayerHealed(value => seen.Add(("named", value)));
        using var tied = current.Events.Subscribe(key, value => seen.Add(("key-tied", value)));
        using var otherGeneration = neighbor.Events.Subscribe(key, value => seen.Add(("neighbor", value)));
        current.DispatchHealedTyped(healed);
        Check(seen.SequenceEqual(new[] { ("key-first", healed), ("named", healed), ("key-tied", healed) }),
            "existing Healed ingress shares priority and registration order for named and keyed handlers");

        high.Dispose();
        named.Dispose();
        current.DispatchHealedTyped(healed);
        Check(seen.Count == 4 && seen[^1] == ("key-tied", healed) &&
            current.HasHealedSubscribers && interest.SequenceEqual(new[] { true, true, true, true, true }),
            "disposing one alias removes only its registration and the remaining keyed handler keeps interest");

        tied.Dispose();
        current.DispatchHealedTyped(healed);
        Check(seen.Count == 4 && !current.HasHealedSubscribers && !current.HasSubscribers(key) &&
            interest.SequenceEqual(new[] { true, true, true, true, true, false }),
            "disposing the last keyed Healed handler clears existing native interest");

        using var retired = current.Events.Subscribe(key, value => seen.Add(("unexpected-retired", value)));
        current.ClearEventSubscriptions();
        current.DispatchHealedTyped(healed);
        neighbor.DispatchHealedTyped(healed);
        Check(!current.HasSubscribers(key) && !interest[^1] && neighbor.HasHealedSubscribers &&
            seen.Count == 5 && seen[^1] == ("neighbor", healed),
            "Healed retirement clears only the retiring generation");
        Expect<ObjectDisposedException>(() => current.Events.Subscribe(key, static _ => { }));
        Expect<ObjectDisposedException>(() => current.Events.PlayerHealed(static _ => { }));
        neighbor.ClearEventSubscriptions();
    }

    private static void ItemPickedUpSharesOneChannel()
    {
        var plugin = new CountingPlugin();
        var key = PluginNotifications.ItemPickedUp;
        var payload = new ItemPickedUpEvent(0, 0, -3, 0, 65535, default, 61, true, ItemPickupSource.Locker);
        var seen = new List<(string Registration, ItemPickedUpEvent Payload)>();
        var interest = new List<bool>();
        plugin.DamageInterestChanged += () => interest.Add(plugin.HasItemPickedUpSubscribers);

        using var keyed = plugin.Events.Subscribe(key, value => seen.Add(("key", value)), priority: 5);
        Check(plugin.HasItemPickedUpSubscribers && plugin.HasSubscribers(key) && interest.SequenceEqual(new[] { true }),
            "a keyed pickup alone enables the existing producer's interest");
        using var named = plugin.Events.ItemPickedUp(value => seen.Add(("named", value)));
        plugin.DispatchItemPickedUpTyped(payload);
        Check(seen.SequenceEqual(new[] { ("key", payload), ("named", payload) }),
            "one pickup producer preserves priority and the identical payload across subscription styles");

        keyed.Dispose();
        plugin.DispatchItemPickedUpTyped(payload);
        Check(seen.Count == 3 && seen[^1] == ("named", payload) &&
            interest.SequenceEqual(new[] { true, true, true }),
            "disposing one registration leaves the other on the same live channel");
        named.Dispose();
        Check(!plugin.HasItemPickedUpSubscribers && !plugin.HasSubscribers(key) &&
            interest.SequenceEqual(new[] { true, true, true, false }),
            "the last pickup subscription clears existing interest");
        plugin.ClearEventSubscriptions();
    }

    private static void ItemDroppedSharesOneChannel()
    {
        var plugin = new CountingPlugin();
        var key = PluginNotifications.ItemDropped;
        var payload = new ItemDroppedEvent(0, 0, -3, 0, 65535, default, 0, ItemDropReason.Scp914);
        var seen = new List<(string Registration, ItemDroppedEvent Payload)>();
        var interest = new List<bool>();
        plugin.DamageInterestChanged += () => interest.Add(plugin.HasItemDroppedSubscribers);

        using var named = plugin.Events.ItemDropped(value => seen.Add(("named", value)));
        using var keyed = plugin.Events.Subscribe(key, value => seen.Add(("key", value)), priority: 5);
        plugin.DispatchItemDroppedTyped(payload);
        Check(seen.SequenceEqual(new[] { ("key", payload), ("named", payload) }) &&
            interest.SequenceEqual(new[] { true, true }),
            "drop aliases share priority, the same payload and Named interest");
        named.Dispose();
        plugin.DispatchItemDroppedTyped(payload);
        Check(seen.Count == 3 && seen[^1] == ("key", payload) && plugin.HasItemDroppedSubscribers,
            "disposing the drop method alias does not remove a keyed subscriber");
        keyed.Dispose();
        Check(!plugin.HasItemDroppedSubscribers && !plugin.HasSubscribers(key) &&
            interest.SequenceEqual(new[] { true, true, true, false }),
            "disposing the last drop alias clears Named interest");
        plugin.ClearEventSubscriptions();
    }

    private static void ExamplePluginReleasesOnlyItsGeneration()
    {
        var key = PluginNotifications.FirearmAdsChanged;
        var aimed = new FirearmAdsChangedEvent(default, 13, 40, true);
        var lowered = new FirearmAdsChangedEvent(default, 13, 40, false);
        var old = new AimCounterPlugin();
        var neighbor = new AimCounterPlugin();
        old.OnEnabled();
        neighbor.OnEnabled();
        old.PublishNotification(key, aimed);
        old.PublishNotification(key, lowered);
        neighbor.PublishNotification(key, aimed);
        Check(old.AimStarts == 1 && neighbor.AimStarts == 1, "the example counts committed aim starts, not aim stops");

        var oldLifetime = old.LifetimeToken;
        old.CancelLifetime();
        old.OnDisabled();
        old.ClearEventSubscriptions();
        Check(oldLifetime.IsCancellationRequested && !old.HasSubscribers(key) &&
            !neighbor.LifetimeToken.IsCancellationRequested && neighbor.HasSubscribers(key),
            "SDK retirement cancels only the old lifetime and releases its generation-owned subscription");

        var next = new AimCounterPlugin();
        next.OnEnabled();
        old.PublishNotification(key, aimed);
        next.PublishNotification(key, aimed);
        neighbor.PublishNotification(key, aimed);
        Check(old.AimStarts == 1 && next.AimStarts == 1 && neighbor.AimStarts == 2,
            "a fresh plugin instance starts at zero while the retired instance receives nothing");
        next.CancelLifetime();
        next.OnDisabled();
        next.ClearEventSubscriptions();
        neighbor.CancelLifetime();
        neighbor.OnDisabled();
        neighbor.ClearEventSubscriptions();
    }

    private static void GameProducerAndNamedSubscriptionsShareAds()
    {
        var current = new CountingPlugin();
        var neighbor = new CountingPlugin();
        var report = new FirearmAdsChangedEvent(default, 13, 40, true);
        var key = PluginNotifications.FirearmAdsChanged;
        var seen = new List<string>();
        int interestChanges = 0;
        current.DamageInterestChanged += () => interestChanges++;
        Check(!current.HasSubscribers(key), "game producer can avoid constructing an unused ADS payload");
        using var named = current.Events.FirearmAdsChanged(value => seen.Add($"named:{value.Serial}"));
        using var typed = current.Events.Subscribe(key, value => seen.Add($"key:{value.Serial}"), priority: 2);
        using var other = neighbor.Events.Subscribe(key, value => seen.Add($"neighbor:{value.Serial}"));
        current.PublishNotification(key, report);
        current.DispatchFirearmAdsChangedTyped(report);
        Check(seen.SequenceEqual(new[] { "key:13", "named:13", "key:13", "named:13" }) && interestChanges == 0,
            "game and named ingress use one ADS channel; ADS stays silent in native mask notifications");
        current.ClearEventSubscriptions();
        current.PublishNotification(key, report);
        neighbor.PublishNotification(key, report);
        Check(!current.HasSubscribers(key) && neighbor.HasSubscribers(key) && seen.Count == 5 && seen[^1] == "neighbor:13",
            "retiring a producer endpoint neither delivers to stale subscribers nor retires its neighbor");
        neighbor.ClearEventSubscriptions();
    }

    private static void NewNotificationsBelongToTheirGeneration()
    {
        var signal = new PluginNotification<NotificationProbe>("declared signal");
        var otherSignal = new PluginNotification<NotificationProbe>("second signal", publishesInterest: false);
        var unused = new PluginNotification<NotificationProbe>("unused signal");
        var plugin = new CountingPlugin();
        Expect<InvalidOperationException>(() => new PluginNotification<NotificationProbe>("too late"));
        var neighbor = new CountingPlugin();
        var scope = (PluginEventSubscriptions)plugin.Events;
        var neighborScope = (PluginEventSubscriptions)neighbor.Events;
        var seen = new List<int>();
        var errors = new List<Exception>();
        var published = new List<bool>();
        var retiring = false;
        var attemptedDuringRetirement = false;
        var blockedDuringRetirement = false;
        plugin.DamageInterestChanged += () =>
        {
            published.Add(plugin.HasSubscribers(signal));
            if (!retiring || attemptedDuringRetirement) return;
            attemptedDuringRetirement = true;
            try { using var unexpected = plugin.Events.Subscribe(unused, static _ => { }); }
            catch (ObjectDisposedException) { blockedDuringRetirement = true; }
        };

        Check(scope.FindNotificationChannel(signal) is null && scope.FindNotificationChannel(otherSignal) is null &&
            neighborScope.FindNotificationChannel(signal) is null, "unobserved new notifications do not allocate channels");
        using var throwing = plugin.Events.Subscribe(signal, value =>
        {
            seen.Add(value.Value);
            throw new InvalidOperationException("declared handler sentinel");
        }, priority: 1);
        using var remaining = plugin.Events.Subscribe(signal, value => seen.Add(-value.Value));
        using var separate = plugin.Events.Subscribe(otherSignal, value => seen.Add(10 * value.Value));
        using var neighborToken = neighbor.Events.Subscribe(signal, value => seen.Add(100 * value.Value));

        var channel = scope.FindNotificationChannel(signal)!;
        var otherChannel = scope.FindNotificationChannel(otherSignal)!;
        var neighborChannel = neighborScope.FindNotificationChannel(signal)!;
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
        Check(blockedDuringRetirement && scope.FindNotificationChannel(unused) is null && neighborChannel.HasSubscribers,
            "retirement refuses unbound registration both during and after cleanup");
        neighbor.ClearEventSubscriptions();
    }
}
