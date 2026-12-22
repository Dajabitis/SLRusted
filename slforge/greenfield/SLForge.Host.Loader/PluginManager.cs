using System.Collections.Immutable;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.Loader;

namespace SLForge.Host.Loader;

public sealed record PluginStorage(string Configuration, string Data);

public sealed class PluginGeneration
{
    internal PluginGeneration(string id, long number, PluginStorage? storage, ImmutableArray<string> requiredIds)
    {
        Id = id;
        Number = number;
        Storage = storage;
        RequiredIds = requiredIds;
    }

    public PluginStorage? Storage { get; }

    public string Id { get; }
    public long Number { get; }
    public ImmutableArray<string> RequiredIds { get; }
}

/// <summary>Bind without running user code. Enable may then create the plugin and fail partway through activation.</summary>
public interface IPluginSession<out T> where T : class
{
    T Enable();

    /// <summary>Revoke ingress, drain callbacks, and release owned resources, including after a partial Enable.</summary>
    void Retire();

    /// <summary>Retry unfinished cleanup without repeating plugin shutdown callbacks. Sessions that finish asynchronously may leave this empty.</summary>
    void RetryRetirement() { }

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

// Process-wide custody: every manager shares one weak-key claim table, including
// managers closed over different plugin contracts or created after a host restart.
internal static class PluginContextCustody
{
    internal static readonly object Gate = new();
    internal static readonly object Claim = new();
    internal static readonly ConditionalWeakTable<AssemblyLoadContext, object> Claimed = new();
}

public sealed class PluginManager<T> where T : class
{
    private const string IdleOwnerRequired = "Lifecycle changes require the idle owner thread.";
    private readonly int ownerThread = Environment.CurrentManagedThreadId;
    private readonly SortedList<string, Generation> active = new(StringComparer.Ordinal);
    private readonly Dictionary<long, Generation> pending = new();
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
        // A sealed roster must refuse before opening, verifying or touching a package.
        if (sealedEmpty) throw new InvalidOperationException("This empty plugin roster is sealed.");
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
        Generation previous = active[id];
        RequireNoDependents(id);
        active.Remove(id);
        Retire(previous);
    }

    /// <summary>Retry the resource obligations of an already unpublished plugin.</summary>
    public bool RetryPluginRetirement(string id)
    {
        using var transition = EnterLifecycle();
        Generation? item = pending.Values.SingleOrDefault(item => StringComparer.Ordinal.Equals(item.Owner.Id, id));
        if (item is null) return false;
        if (!TryCompleteRetirement(item))
            throw new InvalidOperationException($"Generation {item.Owner.Number} was not released.");
        return true;
    }

    public void Reload(string id, PluginImageSource replacementSource)
    {
        using var transition = EnterLifecycle();
        Generation previous = active[id];
        RequireNoDependents(id);
        if (replacementSource.RequiredIds.IsDefault ||
            !previous.Source.RequiredIds.SequenceEqual(replacementSource.RequiredIds, StringComparer.Ordinal))
            throw new InvalidOperationException("Dependency changes require an explicit unload and load.");
        QualifiedPackage replacement = Prepare(id, replacementSource);
        active.Remove(id);
        try { Retire(previous); }
        catch (Exception failure)
        {
            Exception retired = DiscardUnboundAfterFailure(replacement.Generation.Context, failure);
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
        foreach (Generation item in pending.Values.OrderByDescending(item => item.Owner.Number).ToArray())
        {
            try { TryCompleteRetirement(item); }
            catch (Exception error) { errors.Add(error); }
        }
        foreach (Generation item in active.Values.OrderByDescending(item => item.Owner.Number).ToArray())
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
        if (!pending.TryGetValue(generation.Number, out Generation? retired) ||
            !ReferenceEquals(generation, retired.Owner) || !retired.Session.IsRetired)
            throw new InvalidOperationException("Generation is not ready to release.");
        ReleaseContext(retired);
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

    private QualifiedPackage Prepare(string id, PluginImageSource source)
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

    private QualifiedPackage PrepareValidated(string id, PluginImageSource source)
    {
        AssemblyLoadContext context = source.CreateContext();
        if (context is not { IsCollectible: true } ||
            PluginContextCustody.Claimed.TryGetValue(context, out _))
            throw new InvalidOperationException("Package must return a fresh collectible load context.");
        // Any owner thread may claim, but the shared table makes the claim process-wide.
        // Weak keys keep released contexts collectible.
        lock (PluginContextCustody.Gate)
        {
            if (PluginContextCustody.Claimed.TryGetValue(context, out _))
                throw new InvalidOperationException("Package must return a fresh collectible load context.");
            PluginContextCustody.Claimed.Add(context, PluginContextCustody.Claim);
        }
        try
        {
            Type entryType = source.ResolveEntry(context);
            if (!ReferenceEquals(AssemblyLoadContext.GetLoadContext(entryType.Assembly), context))
                throw new InvalidOperationException("Entry type does not belong to the supplied load context.");
            return new QualifiedPackage(
                new Generation(new PluginGeneration(id, checked(++nextGeneration), source.Storage, source.RequiredIds), context, source), entryType);
        }
        catch (Exception failure)
        {
            Exception cleanup = DiscardUnboundAfterFailure(context, failure);
            if (!ReferenceEquals(cleanup, failure)) throw cleanup;
            throw;
        }
    }

    private void Activate(QualifiedPackage prepared)
    {
        Generation generation = prepared.Generation;
        try
        {
            generation.Session = bind(generation.Owner, prepared.EntryType) ?? throw new InvalidOperationException("Binding returned no session.");
        }
        catch (Exception failure)
        {
            ExceptionDispatchInfo.Capture(DiscardUnboundAfterFailure(generation.Context, failure)).Throw();
        }

        try
        {
            generation.Instance = generation.Session.Enable() ?? throw new InvalidOperationException("Activation returned no plugin.");
            active.Add(generation.Owner.Id, generation);
        }
        catch (Exception failure)
        {
            ExceptionDispatchInfo.Capture(RetireAfterFailure(generation, failure)).Throw();
        }
    }

    // Only a bound session can become pending or hold a provider's dependency edge.
    private void Retire(Generation prepared)
    {
        pending.Add(prepared.Owner.Number, prepared);
        Exception? shutdownFailure = null;
        try { prepared.Session.Retire(); }
        catch (Exception failure) { shutdownFailure = failure; }
        finally
        {
            // This generation is already unpublished. Only its session owns any
            // remaining retirement work; pending still retains the context and edges.
            prepared.Instance = null;
        }

        bool acknowledged;
        try { acknowledged = prepared.Session.IsRetired; }
        catch (Exception probe) when (shutdownFailure is not null) { throw new AggregateException(shutdownFailure, probe); }
        if (!acknowledged)
            throw new InvalidOperationException($"Generation {prepared.Owner.Number} was not released.", shutdownFailure);
        try { ReleaseContext(prepared); }
        catch (Exception unload) when (shutdownFailure is not null) { throw new AggregateException(shutdownFailure, unload); }
        if (shutdownFailure is not null) ExceptionDispatchInfo.Capture(shutdownFailure).Throw();
    }

    private void ReleaseContext(Generation prepared)
    {
        prepared.Context.Unload();
        pending.Remove(prepared.Owner.Number);
    }

    private bool TryCompleteRetirement(Generation item)
    {
        if (!item.Session.IsRetired)
        {
            item.Session.RetryRetirement();
            if (!item.Session.IsRetired) return false;
        }
        ReleaseContext(item);
        return true;
    }

    private static Exception DiscardUnboundAfterFailure(AssemblyLoadContext context, Exception failure)
    {
        try { context.Unload(); return failure; }
        catch (Exception cleanup) { return new AggregateException(failure, cleanup); }
    }

    private Exception RetireAfterFailure(Generation prepared, Exception failure)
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
        foreach (Generation candidate in active.Values.Concat(pending.Values))
            if (candidate.Source.RequiredIds.Contains(provider, StringComparer.Ordinal))
                throw new InvalidOperationException($"Plugin '{candidate.Owner.Id}' still requires '{provider}'.");
    }

    private bool HasPending(string id) => pending.Values.Any(item => StringComparer.Ordinal.Equals(item.Owner.Id, id));

    private readonly record struct QualifiedPackage(Generation Generation, Type EntryType);

    private sealed class Generation(PluginGeneration owner, AssemblyLoadContext context, PluginImageSource source)
    {
        internal PluginGeneration Owner { get; } = owner;
        internal AssemblyLoadContext Context { get; } = context;
        internal PluginImageSource Source { get; } = source;
        // Set at binding, before publication or any access through active/pending.
        internal IPluginSession<T> Session { get; set; } = null!;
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
                Generation entry = manager.active.Values[index];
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
