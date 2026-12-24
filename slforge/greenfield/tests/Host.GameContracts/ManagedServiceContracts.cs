using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static class ManagedServiceContracts
{
    internal static void Run()
    {
        var host = CreateHost();
        var other = CreateHost();
        var provider = Program.CreateProbeSource(typeof(ServiceProviderProbe));
        var consumer = Program.CreateProbeSource(typeof(ServiceConsumerProbe)) with { RequiredIds = ["provider"] };
        var failed = Program.CreateProbeSource(typeof(FailedServiceProviderProbe));
        try
        {
            Reject<InvalidOperationException>(() => host.Plugins.Load("failed", failed));
            host.Plugins.Load("provider", provider);
            Plugin first = Get(host, "provider");
            IServiceAccess retired = first.Context.Services;
            Require(ReferenceEquals(retired.Get<IFormatProvider>(), first), "Failed activation retained its registration.");
            Reject<InvalidOperationException>(() => retired.Register<IFormatProvider>((IFormatProvider)first));
            Reject<InvalidOperationException>(() => Task.Run(retired.Get<IFormatProvider>).GetAwaiter().GetResult());
            // A sibling may publish the same CLR service type: each registration is
            // owned by its session and resolves to that session's own instance.
            host.Plugins.Load("duplicate", provider);
            Plugin sibling = Get(host, "duplicate");
            Require(ReferenceEquals(sibling.Context.Services.Get<IFormatProvider>(), sibling),
                "A sibling registration did not resolve to its own instance.");
            Require(ReferenceEquals(first.Context.Services.Get<IFormatProvider>(), first),
                "A sibling registration replaced the original owner's service.");
            Require(ReferenceEquals(retired.Get<IFormatProvider>(), first),
                "A prior handle no longer resolves the original owner's service.");
            Reject<InvalidOperationException>(() => host.Plugins.Load("undeclared", consumer with { RequiredIds = [] }));

            host.Plugins.Load("consumer", consumer);
            Plugin client = Get(host, "consumer");
            Require(ReferenceEquals(client.Context.Services.Get<IFormatProvider>(), first), "Shared CLR type did not resolve to the provider.");
            Reject<InvalidOperationException>(() => host.Plugins.Unload("provider"));
            Reject<InvalidOperationException>(() => host.Plugins.Reload("provider", provider));

            host.Plugins.Load("neighbor", Program.CreateProbeSource(typeof(ServiceConsumerProbe)) with { RequiredIds = ["provider"] });
            host.Plugins.Unload("neighbor");
            host.Plugins.Unload("consumer");
            Reject<ObjectDisposedException>(() => client.Context.Services.Get<IFormatProvider>());
            host.Plugins.Reload("provider", provider);
            Plugin second = Get(host, "provider");
            Require(!ReferenceEquals(first, second) && ReferenceEquals(second.Context.Services.Get<IFormatProvider>(), second),
                "Replacement did not publish its new generation.");
            Reject<ObjectDisposedException>(() => retired.Get<IFormatProvider>());

            other.Plugins.Load("provider", provider);
            Require(ReferenceEquals(Get(other, "provider").Context.Services.Get<IFormatProvider>(), Get(other, "provider")),
                "Different host did not have an independent service registry.");
        }
        finally
        {
            host.Plugins.StopAll();
            other.Plugins.StopAll();
        }
        Console.WriteLine("PASS: managed service registration, owner and dependency scope, rollback, retirement and host isolation");
    }

    private static GameHost CreateHost()
    {
        var registry = new ManagedServiceRegistry();
        return new GameHost((owner, type) => ManagedNotificationSession.Bind(owner, type, null, null, registry),
            (_, _, _) => { }, (_, _, error) => throw error);
    }

    private static Plugin Get(GameHost host, string id)
    {
        using var active = host.Plugins.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
            if (active[i].Owner.Id == id) return active[i].Instance;
        throw new InvalidOperationException($"Missing active plugin '{id}'.");
    }

    private static void Reject<T>(Action action) where T : Exception
    {
        try { action(); }
        catch (T) { return; }
        throw new Exception($"Expected {typeof(T).Name}.");
    }

    private static void Require(bool condition, string message)
    {
        if (!condition) throw new Exception(message);
    }
}

public class ServiceProviderProbe : Plugin, IFormatProvider
{
    public override void OnEnabled() => Context.Services.Register<IFormatProvider>(this);
    public object? GetFormat(Type? formatType) => null;
}

public sealed class FailedServiceProviderProbe : ServiceProviderProbe
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        throw new InvalidOperationException("Service provider startup failed.");
    }
}

public sealed class ServiceConsumerProbe : Plugin
{
    public override void OnEnabled() => _ = Context.Services.Get<IFormatProvider>();
}
