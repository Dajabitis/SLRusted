using System.Collections.Immutable;
using System.Runtime.ExceptionServices;
using System.Runtime.Loader;

namespace SLForge.Host.Loader;

public sealed record PluginStorage(string Configuration, string Data);

public sealed class PluginGeneration
{
    internal PluginGeneration(string id, long number, PluginStorage? storage)
    {
        Id = id;
        Number = number;
        Storage = storage;
    }

    public PluginStorage? Storage { get; }

    public string Id { get; }
    public long Number { get; }
}

/// <summary>Bind without running user code. Enable may then create the plugin and fail partway through activation.</summary>
public interface IPluginSession<out T> where T : class
{
    T Enable();

    /// <summary>Revoke ingress, drain callbacks, and release owned resources, including after a partial Enable.</summary>
    void Retire();

    /// <summary>True only after retention and unregister obligations have been satisfied, even if shutdown code threw.</summary>
    bool IsRetired { get; }
}

/// <summary>Both operations use the same verified immutable package. CreateContext only constructs a fresh collectible context.</summary>
public sealed record PluginImageSource(Func<AssemblyLoadContext> CreateContext, Func<AssemblyLoadContext, Type> ResolveEntry)
{
    public string? DeclaredId { get; init; }
    public ImmutableArray<string> RequiredIds { get; init; } = [];
    public PluginStorage? Storage { get; init; }
}

public readonly record struct ActivePlugin<T>(PluginGeneration Owner, T Instance) where T : class;

public sealed class PluginManager<T> where T : class
{
    private const string IdleOwnerRequired = "Lifecycle changes require the idle owner thread.";
    private readonly int ownerThread = Environment.CurrentManagedThreadId;
    private readonly SortedList<string, Prepared> active = new(StringComparer.Ordinal);
    private readonly Dictionary<long, Prepared> pending = new();
    private readonly Func<PluginGeneration, Type, IPluginSession<T>> bind;
    private bool sealedEmpty;
    private long nextGeneration;
    private long nextScope;
    private long currentScope;

    public PluginManager(Func<PluginGeneration, Type, IPluginSession<T>> bind)
    {
        this.bind = bind ?? throw new ArgumentNullException(nameof(bind));
    }

    /// <summary>Promise that this idle, empty roster will reject every future load. A new host gets a new roster.</summary>
    public bool TrySealEmptyRoster()
    {
        if (Environment.CurrentManagedThreadId != ownerThread || currentScope != 0 || active.Count != 0 || pending.Count != 0)
            return false;
        sealedEmpty = true;
        return true;
    }

    public void Load(string id, PluginImageSource source)
    {
        using var transition = EnterLifecycle();
        RequireLoadableId(id);
        Activate(Prepare(id, source));
    }

    internal void LoadDiscovered(string id, ImmutableArray<string> dependencies, Func<PluginImageSource> open)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException(IdleOwnerRequired);
        bool wasBusy = currentScope != 0;
        using var transition = EnterCallbacks();
        // Preserve qualification before idle-owner refusal, without allowing lifecycle changes during Open.
        RequireLiveDependencies(id, dependencies, discovered: true);
        PluginImageSource source = open();
        if (wasBusy) throw new InvalidOperationException(IdleOwnerRequired);
        RequireLoadableId(id);
        if (!StringComparer.Ordinal.Equals(source.DeclaredId, id) || source.RequiredIds.IsDefault ||
            !source.RequiredIds.SequenceEqual(dependencies, StringComparer.Ordinal))
            throw new InvalidDataException("Opened package differs from the declared identity or dependencies.");
        Activate(PrepareValidated(id, source));
    }

    private void RequireLoadableId(string id)
    {
        if (sealedEmpty) throw new InvalidOperationException("This empty plugin roster is sealed.");
        if (string.IsNullOrWhiteSpace(id) || active.ContainsKey(id) || HasPending(id))
            throw new InvalidOperationException("Missing, active, or retiring plugin ID.");
    }

    public void Unload(string id)
    {
        using var transition = EnterLifecycle();
        Prepared previous = active[id];
        RequireNoDependents(id);
        active.Remove(id);
        Retire(previous);
    }

    public void Reload(string id, PluginImageSource replacementSource)
    {
        using var transition = EnterLifecycle();
        Prepared previous = active[id];
        RequireNoDependents(id);
        if (replacementSource.RequiredIds.IsDefault ||
            !previous.Source.RequiredIds.SequenceEqual(replacementSource.RequiredIds, StringComparer.Ordinal))
            throw new InvalidOperationException("Dependency changes require an explicit unload and load.");
        Prepared replacement = Prepare(id, replacementSource);
        active.Remove(id);
        try { Retire(previous); }
        catch (Exception failure)
        {
            Exception retired = RetireAfterFailure(replacement, failure);
            RestorePreviousAndThrow(id, previous.Source, retired);
            return;
        }

        try { Activate(replacement); }
        catch (Exception failure) { RestorePreviousAndThrow(id, previous.Source, failure); }
    }

    /// <summary>Stop this roster in reverse activation order; retain every unacknowledged session for a later retry.</summary>
    public void StopAll()
    {
        using var transition = EnterLifecycle();
        var errors = new List<Exception>();
        foreach (Prepared item in pending.Values.OrderByDescending(item => item.Owner.Number).ToArray())
        {
            try
            {
                if (item.Session?.IsRetired == true) ReleaseContext(item);
            }
            catch (Exception error) { errors.Add(error); }
        }
        foreach (Prepared item in active.Values.OrderByDescending(item => item.Owner.Number).ToArray())
        {
            try
            {
                RequireNoDependents(item.Owner.Id);
                active.Remove(item.Owner.Id);
                Retire(item);
            }
            catch (Exception error) { errors.Add(error); }
        }
        if (errors.Count != 0) throw new AggregateException("One or more plugin generations failed to stop.", errors);
        if (pending.Count != 0) throw new InvalidOperationException("Plugin retirement is still unacknowledged.");
    }

    public bool HasPendingRetirements
    {
        get
        {
            if (Environment.CurrentManagedThreadId != ownerThread)
                throw new InvalidOperationException("Retirement state belongs to the owner thread.");
            return pending.Count != 0;
        }
    }

    /// <summary>Release an acknowledged generation retained after an incomplete stop. Never forces an unregister.</summary>
    public void CompleteRetirement(PluginGeneration generation)
    {
        using var transition = EnterLifecycle();
        if (!pending.TryGetValue(generation.Number, out Prepared? prepared) ||
            !ReferenceEquals(generation, prepared.Owner) || prepared.Session?.IsRetired != true)
            throw new InvalidOperationException("Generation is not ready to release.");
        ReleaseContext(prepared);
    }

    /// <summary>Owner-thread iteration in ordinal ID order. Do not retain a generation or its instance after the scope.</summary>
    public ActiveView EnterCallbacks()
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Plugin callbacks require the owner thread.");
        long previous = currentScope;
        currentScope = checked(++nextScope);
        return new ActiveView(this, previous, currentScope);
    }

    private ActiveView EnterLifecycle()
    {
        if (Environment.CurrentManagedThreadId != ownerThread || currentScope != 0)
            throw new InvalidOperationException(IdleOwnerRequired);
        return EnterCallbacks();
    }

    private Prepared Prepare(string id, PluginImageSource source)
    {
        if (source.DeclaredId is { } declared && !StringComparer.Ordinal.Equals(declared, id))
            throw new InvalidDataException($"Package declares '{declared}', not '{id}'.");
        RequireLiveDependencies(id, source.RequiredIds, discovered: false);
        return PrepareValidated(id, source);
    }

    private void RequireLiveDependencies(string id, ImmutableArray<string> dependencies, bool discovered)
    {
        if (dependencies.IsDefault || dependencies.Distinct(StringComparer.Ordinal).Count() != dependencies.Length)
            throw new InvalidDataException("A package supplied missing or duplicate dependency metadata.");
        foreach (string required in dependencies)
            if (string.IsNullOrWhiteSpace(required) || StringComparer.Ordinal.Equals(required, id) || !active.ContainsKey(required))
                throw new InvalidOperationException(discovered
                    ? $"Required plugin '{required}' was not activated."
                    : $"Plugin '{id}' requires live plugin '{required}'.");
    }

    private Prepared PrepareValidated(string id, PluginImageSource source)
    {
        AssemblyLoadContext context = source.CreateContext();
        if (context is not { IsCollectible: true } ||
            active.Values.Any(item => ReferenceEquals(item.Context, context)) ||
            pending.Values.Any(item => ReferenceEquals(item.Context, context)))
            throw new InvalidOperationException("Package must return a fresh collectible load context.");
        try
        {
            Type entryType = source.ResolveEntry(context);
            if (!ReferenceEquals(AssemblyLoadContext.GetLoadContext(entryType.Assembly), context))
                throw new InvalidOperationException("Entry type does not belong to the supplied load context.");
            return new Prepared(new PluginGeneration(id, checked(++nextGeneration), source.Storage), context, source, entryType);
        }
        catch (Exception failure)
        {
            try { context.Unload(); }
            catch (Exception cleanup) { throw new AggregateException(failure, cleanup); }
            throw;
        }
    }

    private void Activate(Prepared prepared)
    {
        try
        {
            prepared.Session = bind(prepared.Owner, prepared.EntryType) ?? throw new InvalidOperationException("Binding returned no session.");
            prepared.Instance = prepared.Session.Enable() ?? throw new InvalidOperationException("Activation returned no plugin.");
            active.Add(prepared.Owner.Id, prepared);
        }
        catch (Exception failure)
        {
            ExceptionDispatchInfo.Capture(RetireAfterFailure(prepared, failure)).Throw();
        }
    }

    private void Retire(Prepared prepared)
    {
        if (prepared.Session is null)
        {
            // Qualification acquired the context, but no plugin lifecycle or native ownership began.
            prepared.Context.Unload();
            return;
        }

        pending.Add(prepared.Owner.Number, prepared);
        Exception? shutdownFailure = null;
        try { prepared.Session.Retire(); }
        catch (Exception failure) { shutdownFailure = failure; }

        bool acknowledged;
        try { acknowledged = prepared.Session.IsRetired; }
        catch (Exception probe) when (shutdownFailure is not null) { throw new AggregateException(shutdownFailure, probe); }
        if (!acknowledged)
            throw new InvalidOperationException($"Generation {prepared.Owner.Number} was not released.", shutdownFailure);
        try { ReleaseContext(prepared); }
        catch (Exception unload) when (shutdownFailure is not null) { throw new AggregateException(shutdownFailure, unload); }
        if (shutdownFailure is not null) ExceptionDispatchInfo.Capture(shutdownFailure).Throw();
    }

    private void ReleaseContext(Prepared prepared)
    {
        prepared.Context.Unload();
        pending.Remove(prepared.Owner.Number);
    }

    private Exception RetireAfterFailure(Prepared prepared, Exception failure)
    {
        try { Retire(prepared); return failure; }
        catch (Exception cleanup) { return new AggregateException(failure, cleanup); }
    }

    private void RestorePreviousAndThrow(string id, PluginImageSource previousSource, Exception failure)
    {
        if (HasPending(id))
            throw new InvalidOperationException($"Cannot restore {id}: an earlier generation may still own callbacks.", failure);
        try { Activate(Prepare(id, previousSource)); }
        catch (Exception rollback) { throw new AggregateException("Replacement and rollback both failed.", failure, rollback); }
        throw new InvalidOperationException("Previous code reactivated as a fresh generation; internal state is not restored.", failure);
    }

    private void RequireNoDependents(string provider)
    {
        // An unacknowledged retired consumer may still hold a callback or service from its provider.
        foreach (Prepared candidate in active.Values.Concat(pending.Values))
            if (candidate.Source.RequiredIds.Contains(provider, StringComparer.Ordinal))
                throw new InvalidOperationException($"Plugin '{candidate.Owner.Id}' still requires '{provider}'.");
    }

    private bool HasPending(string id) => pending.Values.Any(item => StringComparer.Ordinal.Equals(item.Owner.Id, id));

    private sealed class Prepared(PluginGeneration owner, AssemblyLoadContext context, PluginImageSource source, Type entryType)
    {
        internal PluginGeneration Owner { get; } = owner;
        internal AssemblyLoadContext Context { get; } = context;
        internal PluginImageSource Source { get; } = source;
        internal Type EntryType { get; } = entryType;
        internal IPluginSession<T>? Session { get; set; }
        internal T? Instance { get; set; }
    }

    public readonly ref struct ActiveView
    {
        private readonly PluginManager<T> manager;
        private readonly long previous;
        private readonly long scope;

        internal ActiveView(PluginManager<T> manager, long previous, long scope)
        {
            this.manager = manager;
            this.previous = previous;
            this.scope = scope;
        }

        public int Count
        {
            get
            {
                RequireCurrent();
                return manager.active.Count;
            }
        }

        public ActivePlugin<T> this[int index]
        {
            get
            {
                RequireCurrent();
                Prepared entry = manager.active.Values[index];
                return new ActivePlugin<T>(entry.Owner, entry.Instance!);
            }
        }

        public void Dispose()
        {
            RequireCurrent();
            manager.currentScope = previous;
        }

        private void RequireCurrent()
        {
            if (manager is null || manager.currentScope != scope)
                throw new InvalidOperationException("Plugin callback scope has expired or is not current.");
        }
    }
}
