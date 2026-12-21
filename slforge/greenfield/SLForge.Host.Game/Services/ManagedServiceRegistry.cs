using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

internal sealed class ManagedServiceRegistry
{
    private readonly int ownerThread = Environment.CurrentManagedThreadId;
    private readonly Dictionary<Type, (Scope Owner, object Value)> services = new();

    internal Scope Bind(PluginGeneration generation) => new(this, generation);

    private void RequireOwner()
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Managed services require the host owner thread.");
    }

    internal sealed class Scope(ManagedServiceRegistry registry, PluginGeneration generation) : IServiceAccess
    {
        private readonly List<Type> published = [];
        private PluginGeneration Generation { get; } = generation;
        private ManagedServiceRegistry? Registry { get; set; } = registry;
        internal bool Registering { get; set; }

        public void Register<T>(T service) where T : class
        {
            var live = RequireLiveRegistry();
            ArgumentNullException.ThrowIfNull(service);
            if (!Registering)
                throw new InvalidOperationException("Services can only be registered during OnEnabled.");
            if (service is ISlForgeAbiService)
                throw new NotSupportedException("Greenfield does not have a native service publication transport.");
            if (!live.services.TryAdd(typeof(T), (this, service)))
                throw new InvalidOperationException($"Service {typeof(T).FullName} is already registered.");
            published.Add(typeof(T));
        }

        public T Get<T>() where T : class
        {
            var live = RequireLiveRegistry();
            if (!live.services.TryGetValue(typeof(T), out var registered))
                throw new KeyNotFoundException($"Service {typeof(T).FullName} is not registered.");
            if (!ReferenceEquals(registered.Owner, this) &&
                !Generation.RequiredIds.Contains(registered.Owner.Generation.Id, StringComparer.Ordinal))
                throw new InvalidOperationException($"Plugin '{Generation.Id}' must declare '{registered.Owner.Generation.Id}' as a dependency.");
            return (T)registered.Value;
        }

        internal void Retire()
        {
            if (Registry is not { } live) return;
            live.RequireOwner();
            Registering = false;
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
}
