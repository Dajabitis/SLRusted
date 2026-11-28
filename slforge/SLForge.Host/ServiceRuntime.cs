using System.Text.Json;
using SLForge.SDK;

/// <summary>Managed-to-managed services and bounded asynchronous requests to Rust.</summary>
sealed class ServiceRuntime
{
    const int MaxPending = 256;
    const int MaxCallsPerExchange = 32;
    readonly object gate = new();
    readonly Dictionary<Type, (Context Owner, object Value)> services = new();
    readonly Dictionary<ulong, Pending> pending = new();
    readonly Queue<Pending> queue = new();
    readonly Dictionary<ulong, Subscription> subscriptions = new();
    ulong nextId;
    static readonly JsonSerializerOptions JsonOptions = new() { PropertyNameCaseInsensitive = true };

    sealed record Pending(ulong Id, Context Owner, string Service, uint Version, string Method,
        JsonElement Arguments, TaskCompletionSource<JsonElement> Completion);
    sealed record Subscription(ulong Id, Context Owner, string Service, uint Version, string Name, Action<JsonElement> Callback);

    public Context Create(string id, ulong generation, bool module) => new(this, id, generation, module);

    public sealed class Context : IModuleContext, IServiceAccess, IRemoteClient
    {
        readonly ServiceRuntime runtime;
        readonly Dictionary<Type, object> proxies = new();
        internal readonly string Id;
        internal readonly ulong Generation;
        internal readonly bool IsModule;
        internal bool Active = true;
        internal bool Registering;
        internal Context(ServiceRuntime runtime, string id, ulong generation, bool module)
        { this.runtime = runtime; Id = id; Generation = generation; IsModule = module; }
        public IServiceAccess Services => this;
        public IRemoteClient Remote => this;

        public void Register<T>(T service) where T : class
        {
            ArgumentNullException.ThrowIfNull(service);
            lock (runtime.gate)
            {
                if (!Active || !IsModule || !Registering) throw new InvalidOperationException("Services may only be registered during module startup");
                if (!runtime.services.TryAdd(typeof(T), (this, service))) throw new InvalidOperationException("Service type already registered");
            }
        }

        public T Get<T>() where T : class
        {
            lock (runtime.gate)
            {
                if (!Active) throw new ObjectDisposedException(Id);
                if (runtime.services.TryGetValue(typeof(T), out var entry) && entry.Owner.Active) return (T)entry.Value;
                if (proxies.TryGetValue(typeof(T), out var existing)) return (T)existing;
                if (!Attribute.IsDefined(typeof(T), typeof(RemoteServiceAttribute))) throw new KeyNotFoundException($"Service {typeof(T).FullName} is not registered");
                var proxy = Activator.CreateInstance(typeof(T), this) as T ?? throw new InvalidOperationException("Invalid generated service proxy");
                proxies.Add(typeof(T), proxy);
                return proxy;
            }
        }

        public async Task<T> CallAsync<T>(string service, uint version, string method, object arguments)
        {
            if (string.IsNullOrWhiteSpace(service) || service.Length > 128 || string.IsNullOrWhiteSpace(method) || method.Length > 80 || version == 0)
                throw new ArgumentException("Invalid service identity or method");
            var argumentsJson = JsonSerializer.SerializeToElement(arguments);
            if (System.Text.Encoding.UTF8.GetByteCount(argumentsJson.GetRawText()) > 1024) throw new ArgumentException("Arguments too large");
            Pending call;
            lock (runtime.gate)
            {
                if (!Active) throw new ObjectDisposedException(Id);
                if (runtime.pending.Count >= MaxPending || runtime.queue.Count >= MaxPending) throw new InvalidOperationException("Remote request queue is full");
                var id = checked(++runtime.nextId);
                call = new Pending(id, this, service, version, method, argumentsJson,
                    new TaskCompletionSource<JsonElement>(TaskCreationOptions.RunContinuationsAsynchronously));
                runtime.pending.Add(id, call);
                runtime.queue.Enqueue(call);
            }
            try
            {
                var value = await call.Completion.Task.WaitAsync(TimeSpan.FromSeconds(5)).ConfigureAwait(false);
                return value.Deserialize<T>(JsonOptions) ?? throw new InvalidDataException("Invalid remote result");
            }
            finally { lock (runtime.gate) runtime.pending.Remove(call.Id); }
        }

        public IDisposable Subscribe<T>(string service, uint version, string name, Action<T> handler)
        {
            ArgumentNullException.ThrowIfNull(handler);
            if (string.IsNullOrWhiteSpace(service) || service.Length > 128 || string.IsNullOrWhiteSpace(name) || name.Length > 80 || version == 0)
                throw new ArgumentException("Invalid service identity or event");
            lock (runtime.gate)
            {
                if (!Active) throw new ObjectDisposedException(Id);
                if (runtime.subscriptions.Count >= MaxPending) throw new InvalidOperationException("Subscription limit reached");
                var id = checked(++runtime.nextId);
                runtime.subscriptions.Add(id, new Subscription(id, this, service, version, name, payload =>
                {
                    var value = payload.Deserialize<T>(JsonOptions);
                    if (value is not null) handler(value);
                }));
                return new Lease(runtime, id);
            }
        }

        internal object[] TakeProxies() { lock (runtime.gate) { var values = proxies.Values.ToArray(); proxies.Clear(); return values; } }
    }

    sealed class Lease : IDisposable
    {
        readonly ServiceRuntime owner;
        readonly ulong id;
        public Lease(ServiceRuntime owner, ulong id) { this.owner = owner; this.id = id; }
        public void Dispose() { lock (owner.gate) owner.subscriptions.Remove(id); }
    }

    public object[] DrainCalls()
    {
        lock (gate)
        {
            var calls = new List<object>();
            while (calls.Count < MaxCallsPerExchange && queue.TryDequeue(out var call))
            {
                if (!call.Owner.Active || !pending.ContainsKey(call.Id)) continue;
                calls.Add(new { callId = call.Id, owner = call.Owner.Id, generation = call.Owner.Generation,
                    service = call.Service, version = call.Version, method = call.Method, arguments = call.Arguments });
            }
            return calls.ToArray();
        }
    }

    public void Complete(JsonElement results)
    {
        foreach (var result in results.EnumerateArray())
        {
            Pending? call;
            lock (gate) { if (!pending.Remove(result.GetProperty("callId").GetUInt64(), out call)) continue; }
            if (result.GetProperty("ok").GetBoolean()) call.Completion.TrySetResult(result.GetProperty("value").Clone());
            else
            {
                var error = result.GetProperty("error");
                call.Completion.TrySetException(new ServiceCallException(error.GetProperty("code").GetString() ?? "error", error.GetProperty("message").GetString() ?? "Service failed"));
            }
        }
    }

    public void Publish(JsonElement events)
    {
        foreach (var item in events.EnumerateArray())
        {
            var service = item.GetProperty("service").GetString();
            var version = item.GetProperty("version").GetUInt32();
            var name = item.GetProperty("name").GetString();
            Subscription[] matches;
            lock (gate) matches = subscriptions.Values.Where(s => s.Owner.Active && s.Service == service && s.Version == version && s.Name == name).ToArray();
            foreach (var subscription in matches)
            {
                try { subscription.Callback(item.GetProperty("payload")); }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {subscription.Owner.Id} service event: {error}"); }
            }
        }
    }

    public void Remove(Context context)
    {
        Pending[] cancelled;
        lock (gate)
        {
            context.Active = false;
            foreach (var type in services.Where(p => p.Value.Owner == context).Select(p => p.Key).ToArray()) services.Remove(type);
            foreach (var id in subscriptions.Where(p => p.Value.Owner == context).Select(p => p.Key).ToArray()) subscriptions.Remove(id);
            cancelled = pending.Values.Where(p => p.Owner == context).ToArray();
            foreach (var call in cancelled) pending.Remove(call.Id);
            var remaining = queue.Where(p => p.Owner != context).ToArray();
            queue.Clear();
            foreach (var call in remaining) queue.Enqueue(call);
        }
        foreach (var call in cancelled) call.Completion.TrySetException(new ObjectDisposedException(context.Id));
        foreach (var proxy in context.TakeProxies().OfType<IDisposable>())
            try { proxy.Dispose(); } catch (Exception error) { Console.Error.WriteLine(error); }
    }
}
