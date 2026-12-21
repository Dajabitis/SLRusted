namespace SLForge.SDK.Plugin;

public abstract partial class Plugin
{
    partial void InitializePublicContent()
    {
        customItems.Owner = this;
        customEffects.Owner = this;
    }

    partial void ClearPublicContent()
    {
        customItems.ClearBehaviors();
        customEffects.ClearBehaviors();
    }

    /// <summary>
    /// Observe another plugin's registered item by its stable definition ID and
    /// vanilla appearance. No dependency on that plugin's collectible assembly.
    /// The callback runs on the owner queue and is skipped for a stale player.
    /// </summary>
    protected IDisposable OnItemUsed<T>(Action<ItemUsedEvent> handler) where T : CustomItem, new()
    {
        ArgumentNullException.ThrowIfNull(handler);
        return new ItemObserver<T>(this, handler);
    }

    sealed class ItemObserver<T> : IDisposable where T : CustomItem, new()
    {
        readonly Plugin plugin;
        readonly Action<ItemUsedEvent> callback;
        IDisposable? token;

        internal ItemObserver(Plugin plugin, Action<ItemUsedEvent> callback)
        {
            this.plugin = plugin;
            this.callback = callback;
            _ = ItemKind<T>.Id; // initialize metadata outside a borrowed native event
            token = plugin.Events.Inventory.ItemUseCompleted(Completed);
        }

        void Completed(ItemUseCompletedEvent ev)
        {
            if (!ev.IncarnationIdentity.IsComplete || ev.CustomGeneration == 0 || ev.CustomTypeGeneration == 0 || ev.CustomState is null
                || ev.CustomTypeId != ItemKind<T>.Id || ev.ItemType != ItemKind<T>.Appearance) return;
            plugin.Defer(() =>
            {
                if (Volatile.Read(ref token) is not null && ev.TryGetPlayer(out var player) && player.IsAlive)
                    callback(new ItemUsedEvent(player, ev));
            });
        }

        public void Dispose() => Interlocked.Exchange(ref token, null)?.Dispose();
    }
}

public partial interface IPluginCustomItems
{
    /// <summary>Register once from OnServerReady. The owner automatically unregisters on unload.</summary>
    CustomItemType Register<T>() where T : CustomItem, new();
}

internal sealed partial class PluginCustomItemRegistry
{
    internal Plugin? Owner;
    sealed record Binding(CustomItemType Registration, CustomItem Definition);
    Dictionary<string, Binding>? definitions;
    IDisposable? used;

    public CustomItemType Register<T>() where T : CustomItem, new()
    {
        var owner = Owner ?? throw new ObjectDisposedException(nameof(IPluginCustomItems));
        var definition = new T();
        definition.Bind(owner);
        if (definition.Id != ItemKind<T>.Id || definition.Appearance != ItemKind<T>.Appearance)
            throw new InvalidOperationException("The item's Id and Appearance must be constant.");

        var registration = Register(definition.Id, definition.Appearance);
        try
        {
            used ??= owner.Events.Inventory.ItemUseCompleted(Completed);
            (definitions ??= new(StringComparer.Ordinal)).Add(registration.Id, new(registration, definition));
            return registration;
        }
        catch
        {
            registration.Dispose();
            throw;
        }
    }

    void Completed(ItemUseCompletedEvent ev)
    {
        if (Owner is not { } owner || !ev.IncarnationIdentity.IsComplete || ev.CustomGeneration == 0 || ev.CustomState is null
            || ev.CustomTypeId is not { } id || definitions is null || !definitions.TryGetValue(id, out var bound)
            || ev.CustomTypeGeneration != bound.Registration.Generation || ev.ItemType != bound.Registration.Appearance)
            return;
        // Never re-read by serial: consumed items are gone by the time the owner queue drains.
        // The native incarnation rotates even when re-assigning the same role.
        owner.Defer(() =>
        {
            if (definitions is not null && definitions.TryGetValue(id, out var current)
                && ReferenceEquals(bound, current) && ev.TryGetPlayer(out var player) && player.IsAlive)
                bound.Definition.OnUsed(new ItemUsedEvent(player, ev));
        });
    }

    void Unbind(CustomItemType registration)
    {
        if (definitions is null || !definitions.TryGetValue(registration.Id, out var bound)
            || !ReferenceEquals(bound.Registration, registration)) return;
        definitions.Remove(registration.Id);
        if (definitions.Count == 0)
        {
            used?.Dispose();
            used = null;
        }
    }

    internal void ClearBehaviors()
    {
        Owner = null;
        definitions?.Clear();
        used?.Dispose();
        used = null;
    }
}

public partial interface IPluginCustomEffects
{
    /// <summary>Register a server-only behavior. The native registry owns timing, stacks and validity.</summary>
    CustomEffectType Register<T>() where T : CustomEffect, new();
}

internal sealed partial class PluginCustomEffectRegistry
{
    internal Plugin? Owner;
    sealed record Binding(CustomEffectType Registration, Func<CustomEffect> Create)
    {
        internal bool Retired;
    }

    // Per-generation managed behavior only: no second clock, numeric state,
    // reapplication rules or native object store. The host owns those.
    sealed class Behavior(Binding binding)
    {
        internal readonly Binding Definition = binding;
        internal CustomEffect? Instance;
        internal CustomEffectRemovedCause? Ended;
    }

    Dictionary<string, Binding>? definitions;
    Dictionary<ulong, Behavior>? active;
    IDisposable? applied, ticked, removed;

    public CustomEffectType Register<T>() where T : CustomEffect, new()
    {
        var owner = Owner ?? throw new ObjectDisposedException(nameof(IPluginCustomEffects));
        var registration = Register(EffectKind<T>.Id, EffectKind<T>.Interval);
        try
        {
            applied ??= owner.Events.Effect.CustomEffectApplied(Applied);
            ticked ??= owner.Events.Effect.CustomEffectTicked(Ticked);
            removed ??= owner.Events.Effect.CustomEffectRemoved(Removed);
            (definitions ??= new(StringComparer.Ordinal)).Add(registration.Id, new(registration, static () => new T()));
            return registration;
        }
        catch
        {
            registration.Dispose();
            throw;
        }
    }

    void Applied(CustomEffectAppliedEvent ev)
    {
        if (Owner is not { } owner || !ev.IncarnationIdentity.IsComplete || ev.InstanceGeneration == 0
            || definitions is null || !definitions.TryGetValue(ev.TypeId, out var bound))
            return;

        var entry = new Behavior(bound);
        var running = active ??= new();
        running.Add(ev.InstanceGeneration, entry);
        try { owner.Defer(Start); }
        catch
        {
            running.Remove(ev.InstanceGeneration);
            throw;
        }

        void Start()
        {
            try
            {
                if (bound.Retired || entry.Ended is not null || !ev.TryGetInstance(out var live)) return;
                var instance = bound.Create();
                instance.Start(owner, live, ev);
                entry.Instance = instance;
                // The callback itself may have removed its stack.
                if (entry.Ended is { } cause) owner.Defer(() => instance.End(cause));
            }
            finally
            {
                if (entry.Instance is null && running.TryGetValue(ev.InstanceGeneration, out var current)
                    && ReferenceEquals(current, entry)) running.Remove(ev.InstanceGeneration);
            }
        }
    }

    void Ticked(CustomEffectTickedEvent ev)
    {
        if (Owner is not { } owner || !ev.IncarnationIdentity.IsComplete || active is null
            || !active.TryGetValue(ev.InstanceGeneration, out var entry))
            return;
        owner.Defer(() =>
        {
            // A final periodic tick can share an update with expiry. A manual
            // removal or a role change instead invalidates already queued work.
            if (entry.Definition.Retired || entry.Ended is not (null or CustomEffectRemovedCause.Expired)) return;
            if (entry.Instance is { } instance && instance.TryGetPlayer(out _))
                instance.Tick(ev);
        });
    }

    void Removed(CustomEffectRemovedEvent ev)
    {
        // Retire synchronously even if the bounded owner queue rejects a callback.
        if (active is null || !active.Remove(ev.InstanceGeneration, out var entry)) return;
        entry.Ended = ev.Cause;
        if (entry.Instance is { } instance)
            Owner?.Defer(() => instance.End(ev.Cause));
    }

    void Unbind(CustomEffectType registration)
    {
        if (definitions is null || !definitions.TryGetValue(registration.Id, out var bound)
            || !ReferenceEquals(bound.Registration, registration)) return;
        bound.Retired = true;
        definitions.Remove(registration.Id);
        if (definitions.Count == 0) StopListening();
        else if (active is not null)
        {
            // Unregister can return stale after the native owner already retired.
            foreach (var (generation, entry) in active)
                if (ReferenceEquals(entry.Definition, bound)) active.Remove(generation);
        }
    }

    void StopListening()
    {
        active?.Clear();
        applied?.Dispose();
        ticked?.Dispose();
        removed?.Dispose();
        applied = ticked = removed = null;
    }

    internal void ClearBehaviors()
    {
        Owner = null;
        definitions?.Clear();
        StopListening();
    }
}
