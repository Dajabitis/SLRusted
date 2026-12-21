using System.Reflection;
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

        GenerationChannelOwnershipTests();
    }

    private static void GenerationChannelOwnershipTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected scheduling"));
        var neighbor = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected scheduling"));
        using var neighborToken = neighbor.PlayerDied(static _ => { });

        var ignore = typeof(Program).GetMethod(nameof(IgnoreOwnershipEvent), BindingFlags.Static | BindingFlags.NonPublic)!;
        var registrations = new List<(string Name, Func<IDisposable> Subscribe)>();
        (Type Contract, object Target)[] surfaces =
            [(typeof(IPluginEvents), scope), (typeof(ItemUseSubscriptions), scope.ItemUse), (typeof(ReloadSubscriptions), scope.Reload)];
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
        Check(!registrations.Any(static r => r.Name == "IPluginEvents.Subscribe" ||
                r.Name.EndsWith(".ItemUseStarted", StringComparison.Ordinal) ||
                r.Name.EndsWith(".ItemUseActivated", StringComparison.Ordinal) ||
                r.Name.EndsWith(".ItemUseCompleted", StringComparison.Ordinal) ||
                r.Name.EndsWith(".ItemUseCancelled", StringComparison.Ordinal) ||
                r.Name.EndsWith(".ReloadStarted", StringComparison.Ordinal) ||
                r.Name.EndsWith(".ReloadCompleted", StringComparison.Ordinal) ||
                r.Name.EndsWith(".ReloadCancelled", StringComparison.Ordinal)),
            "declarative or flat alias subscription surfaces must not exist");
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
