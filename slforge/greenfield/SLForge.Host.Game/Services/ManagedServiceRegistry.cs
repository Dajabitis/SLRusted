using System.Reflection;
using System.Runtime.ExceptionServices;
using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

internal sealed class ManagedServiceRegistry
{
    private readonly int ownerThread = Environment.CurrentManagedThreadId;
    private readonly Dictionary<Type, (Scope Owner, object Value)> services = new();
    private readonly Dictionary<(string Id, uint Version), (Scope Owner, ISlForgeAbiService Value)> abiServices = new();

    internal Scope Bind(PluginGeneration generation) => new(this, generation);

    internal byte[] Call(string service, uint version, string method, ReadOnlySpan<byte> payload)
    {
        RequireOwner();
        if (!abiServices.TryGetValue((service, version), out var registered) || !registered.Owner.Active)
            throw new ServiceCallException("not_found", "Managed service is not active.");

        var target = registered.Owner.Generation;
        object? previous = SlForgeNative.SubscriptionTag;
        if (previous is PluginGeneration caller && !ReferenceEquals(caller, target) &&
            !caller.RequiredIds.Contains(target.Id, StringComparer.Ordinal))
            throw new ServiceCallException("forbidden", $"Plugin '{caller.Id}' must declare '{target.Id}' as a dependency.");
        SlForgeNative.SubscriptionTag = target;
        try { return registered.Value.Call(method, payload); }
        finally { SlForgeNative.SubscriptionTag = previous; }
    }

    private void RequireOwner()
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Managed services require the host owner thread.");
    }

    internal sealed class Scope(ManagedServiceRegistry registry, PluginGeneration generation) : IServiceAccess
    {
        private readonly List<Type> published = [];
        private readonly List<(string Id, uint Version)> publishedAbi = [];
        internal PluginGeneration Generation { get; } = generation;
        private ManagedServiceRegistry? Registry { get; set; } = registry;
        internal bool Registering { get; set; }
        internal bool Active { get; set; }

        public void Register<T>(T service) where T : class
        {
            var live = RequireLiveRegistry();
            ArgumentNullException.ThrowIfNull(service);
            if (!Registering)
                throw new InvalidOperationException("Services can only be registered during OnEnabled.");
            (string Id, uint Version)? abiKey = null;
            if (service is ISlForgeAbiService abi)
            {
                string id = abi.ServiceId;
                uint version = abi.Version;
                if (!ValidName(id) || version == 0)
                    throw new ArgumentException("Managed ABI service requires a valid ID and a nonzero version.", nameof(service));
                if (live.abiServices.ContainsKey((id, version)))
                    throw new InvalidOperationException($"Service '{id}' version {version} is already registered.");
                abiKey = (id, version);
            }
            if (!live.services.TryAdd(typeof(T), (this, service)))
                throw new InvalidOperationException($"Service {typeof(T).FullName} is already registered.");
            published.Add(typeof(T));
            if (abiKey is { } key)
            {
                live.abiServices.Add(key, (this, (ISlForgeAbiService)service));
                publishedAbi.Add(key);
            }
        }

        public T Get<T>() where T : class
        {
            var live = RequireLiveRegistry();
            if (!live.services.TryGetValue(typeof(T), out var registered))
            {
                if (typeof(T).IsDefined(typeof(SlForgeServiceAttribute)))
                {
                    try
                    {
                        return Activator.CreateInstance(typeof(T)) as T
                            ?? throw new InvalidOperationException("Invalid generated service proxy.");
                    }
                    catch (TargetInvocationException error) when (error.InnerException is ServiceCallException inner)
                    {
                        ExceptionDispatchInfo.Throw(inner);
                        throw;
                    }
                }
                throw new KeyNotFoundException($"Service {typeof(T).FullName} is not registered.");
            }
            if (!registered.Owner.Active && !ReferenceEquals(registered.Owner, this))
                throw new KeyNotFoundException($"Service {typeof(T).FullName} is not active.");
            if (!ReferenceEquals(registered.Owner, this) &&
                !Generation.RequiredIds.Contains(registered.Owner.Generation.Id, StringComparer.Ordinal))
                throw new InvalidOperationException($"Plugin '{Generation.Id}' must declare '{registered.Owner.Generation.Id}' as a dependency.");
            return (T)registered.Value;
        }

        internal void Retire()
        {
            if (Registry is not { } live) return;
            live.RequireOwner();
            Active = false;
            Registering = false;
            foreach (var key in publishedAbi) live.abiServices.Remove(key);
            publishedAbi.Clear();
            foreach (Type type in published) live.services.Remove(type);
            published.Clear();
            Registry = null;
        }

        private ManagedServiceRegistry RequireLiveRegistry()
        {
            var live = Registry ?? throw new ObjectDisposedException(Generation.Id);
            live.RequireOwner();
            return live;
        }
    }

    internal static bool ValidName(string? name) =>
        name is { Length: > 0 and <= 128 } && name.All(c => char.IsAsciiLetterOrDigit(c) || c is '.' or '_' or '-');
}
