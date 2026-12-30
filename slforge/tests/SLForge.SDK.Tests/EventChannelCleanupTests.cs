using System.Reflection;
using System.Runtime.CompilerServices;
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

        DisposedDoorSubscriptionReleasesRetiredPlugin();
        GenerationChannelOwnershipTests();
        RetiredInFlightHandlerDrains();
    }

    private static void DisposedDoorSubscriptionReleasesRetiredPlugin()
    {
        // A caller may retain the already disposed public IDisposable beyond plugin retirement.
        foreach (bool clearFirst in new[] { false, true })
        {
            var (token, plugin) = CreateDisposedDoorSubscription(clearFirst);
            try
            {
                GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
                GC.WaitForPendingFinalizers();
                GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
                Check(!plugin.IsAlive, "disposed DoorInteracted token must not root the retired plugin");
            }
            finally { GC.KeepAlive(token); }
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static (IDisposable, WeakReference) CreateDisposedDoorSubscription(bool clearFirst)
    {
        var plugin = new CountingPlugin();
        int deliveries = 0;
        var token = plugin.Events.Facility.DoorInteracted(_ => deliveries++);
        var channel = plugin.EventChannels.DoorInteractedChannel;
        var value = new DoorInteractedEvent(1, 17, 42, 7, 77, 2, true);
        channel.Publish(value);
        Check(deliveries == 1 && channel.HasSubscribers, "live public DoorInteracted subscription delivers once");

        if (clearFirst) plugin.ClearEventSubscriptions();
        token.Dispose();
        if (!clearFirst) plugin.ClearEventSubscriptions();
        token.Dispose(); // A stale or already disposed token remains idempotent.
        channel.Publish(value);
        Check(deliveries == 1 && !channel.HasSubscribers, "retired DoorInteracted subscription cannot receive another event");
        return (token, new WeakReference(plugin));
    }

    private static void RetiredInFlightHandlerDrains()
    {
        using var removed = new ManualResetEventSlim();
        using var release = new ManualResetEventSlim();
        using var clearing = new ManualResetEventSlim();
        var channel = new EventChannel<int>();
        IDisposable? token = null;
        token = channel.Subscribe(_ =>
        {
            token!.Dispose();
            removed.Set();
            if (!release.Wait(TimeSpan.FromSeconds(8))) throw new TimeoutException("callback not released");
        }, 0);
        var dispatch = Task.Factory.StartNew(() => channel.Dispatch(1, static error => throw error),
            CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
        Task? retirement = null;
        bool returnedEarly = false;
        try
        {
            Check(removed.Wait(TimeSpan.FromSeconds(4)), "self-disposed callback entered");
            retirement = Task.Factory.StartNew(() =>
            {
                clearing.Set();
                channel.Clear();
            }, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
            Check(clearing.Wait(TimeSpan.FromSeconds(4)), "retirement entered");
            returnedEarly = retirement.Wait(TimeSpan.FromMilliseconds(300));
        }
        finally
        {
            release.Set();
            dispatch.WaitAsync(TimeSpan.FromSeconds(4)).GetAwaiter().GetResult();
            retirement?.WaitAsync(TimeSpan.FromSeconds(4)).GetAwaiter().GetResult();
        }
        Check(!returnedEarly, "generation retirement drains a previously self-disposed in-flight callback");
    }

    private static void GenerationChannelOwnershipTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected scheduling"));
        var neighbor = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected scheduling"));
        using var neighborToken = neighbor.Player.Died(static _ => { });

        var ignore = typeof(Program).GetMethod(nameof(IgnoreOwnershipEvent), BindingFlags.Static | BindingFlags.NonPublic)!;
        var registrations = new List<(string Name, Func<IDisposable> Subscribe)>();
        (Type Contract, object Target)[] surfaces =
            typeof(IPluginEvents).GetProperties().Select(p => (p.PropertyType, p.GetValue(scope)!)).ToArray();
        foreach (var (contract, target) in surfaces)
        {
            foreach (var member in contract.GetMethods().Where(static method => !method.IsGenericMethod && method.ReturnType == typeof(IDisposable)))
            {
                var handlerType = member.GetParameters()[0].ParameterType;
                var handler = ignore.MakeGenericMethod(handlerType.GetGenericArguments().Single()).CreateDelegate(handlerType);
                registrations.Add(($"{contract.Name}.{member.Name}", () => (IDisposable)member.Invoke(target, [handler, 0])!));
            }
        }

        var registrationNotifications = 0;
        scope.DamageInterestChanged = () => registrationNotifications++;
        var tokens = registrations.Select(static registration => registration.Subscribe()).ToArray();
        var retirementNotifications = 0;
        var states = new List<(bool ItemUseCancelled, bool ShotFired, bool ReloadStarted)>();
        scope.DamageInterestChanged = () =>
        {
            retirementNotifications++;
            var state = (scope.ItemUse.CancelledChannel.HasSubscribers, scope.ShotFiredChannel.HasSubscribers, scope.Reload.StartedChannel.HasSubscribers);
            if (states.Count == 0 || states[^1] != state)
                states.Add(state);
        };
        scope.Clear();
        foreach (var token in tokens) token.Dispose();

        // Typed registration is the sole mechanism: one retirement publication per gated channel.
        Check(registrationNotifications == retirementNotifications,
            $"one retirement publication per gated channel: {registrationNotifications} registrations; " +
            $"{retirementNotifications} retirements");
        Check(registrations.Select(static r => r.Name).Distinct(StringComparer.Ordinal).Count() == registrations.Count,
            "duplicate subscription surface");
        Check(!registrations.Any(static r => r.Name.StartsWith("IPluginEvents.", StringComparison.Ordinal)),
            "all typed registrations are domain members");
        Check(states.SequenceEqual(new[]
            { (true, true, true), (false, true, true), (false, false, true), (false, false, false) }),
            "gated channels publish retirement in the original order across family boundaries");

        foreach (var (name, subscribe) in registrations)
        {
            try { using var unexpected = subscribe(); }
            catch (TargetInvocationException error) when (error.InnerException is ObjectDisposedException) { continue; }
            throw new InvalidOperationException($"Retired generation accepted {name}");
        }
        Check(neighbor.PlayerDiedChannel.HasSubscribers, "retiring all subscription surfaces leaves the neighboring generation active");
    }

    private static void IgnoreOwnershipEvent<T>(T value) { }
}
