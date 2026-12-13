namespace SLForge.SDK.Events;

/// <summary>Typed event subscriptions owned by one plugin instance/generation.</summary>
public interface IPluginEvents
{
    /// <summary>
    /// Subscribes to completed role assignments. Higher priority runs first; ties keep
    /// registration order. The returned token unsubscribes. All subscriptions die with
    /// the plugin instance on unload/reload, and the legacy
    /// <see cref="Plugin.OnRoleChanged"/> override runs after typed handlers of the same plugin.
    /// </summary>
    IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0);

    /// <summary>Subscribes to players being added (before authentication). Same lifetime/priority rules as <see cref="RoleChanged"/>; typed handlers run before the legacy virtual.</summary>
    IDisposable PlayerAdded(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>Subscribes to players becoming ready (joined). Same rules as <see cref="PlayerAdded"/>.</summary>
    IDisposable PlayerJoined(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>Subscribes to players about to be removed. Same rules as <see cref="PlayerAdded"/>.</summary>
    IDisposable PlayerLeaving(Action<PlayerEvent> handler, int priority = 0);

    /// <summary>
    /// Subscribes before damage commits, with the same staged mutation rules as the
    /// legacy virtual: handlers of one plugin share one args instance in priority
    /// order, then the virtual runs; invalid mutations discard only that plugin's step.
    /// </summary>
    IDisposable BeforeDamage(Action<BeforeDamageEvent> handler, int priority = 0);

    /// <summary>Subscribes before a role assignment commits. Same staged rules as <see cref="BeforeDamage"/>.</summary>
    IDisposable BeforeRoleChange(Action<BeforeRoleChangeEvent> handler, int priority = 0);

    /// <summary>Subscribes after a player dies through the damage pipeline. Informational only.</summary>
    IDisposable PlayerDied(Action<PlayerDiedEvent> handler, int priority = 0);

    /// <summary>Subscribes after health increases through the central add-health path. Informational only.</summary>
    IDisposable PlayerHealed(Action<PlayerHealedEvent> handler, int priority = 0);

    /// <summary>Subscribes when an effect intensity changes through Session effect entry points. Informational only.</summary>
    IDisposable EffectStateChanged(Action<EffectStateChangedEvent> handler, int priority = 0);
}

internal sealed class PluginEventSubscriptions : IPluginEvents
{
    readonly object gate = new();
    readonly List<Entry> roleChanged = new();
    readonly List<PlayerEntry> playerAdded = new();
    readonly List<PlayerEntry> playerJoined = new();
    readonly List<PlayerEntry> playerLeaving = new();
    readonly List<DamageEntry> damageHandlers = new();
    long sequence;
    bool stopped;

    sealed record DamageEntry(Action<BeforeDamageEvent> Handler, int Priority, long Sequence);

    readonly List<RoleChangeEntry> roleChangeHandlers = new();

    sealed record RoleChangeEntry(Action<BeforeRoleChangeEvent> Handler, int Priority, long Sequence);

    readonly List<HandlerEntry<PlayerDiedEvent>> diedHandlers = new();
    readonly List<HandlerEntry<PlayerHealedEvent>> healedHandlers = new();
    readonly List<HandlerEntry<EffectStateChangedEvent>> effectHandlers = new();

    sealed record HandlerEntry<T>(Action<T> Handler, int Priority, long Sequence);

    public IDisposable PlayerDied(Action<PlayerDiedEvent> handler, int priority = 0) =>
        SubscribeTo(diedHandlers, handler, priority);

    public IDisposable PlayerHealed(Action<PlayerHealedEvent> handler, int priority = 0) =>
        SubscribeTo(healedHandlers, handler, priority);

    public IDisposable EffectStateChanged(Action<EffectStateChangedEvent> handler, int priority = 0) =>
        SubscribeTo(effectHandlers, handler, priority);

    IDisposable SubscribeTo<T>(List<HandlerEntry<T>> list, Action<T> handler, int priority)
    {
        ArgumentNullException.ThrowIfNull(handler);
        HandlerEntry<T> entry;
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            entry = new HandlerEntry<T>(handler, priority, sequence++);
            list.Add(entry);
        }
        return new GenericSubscription<T>(this, list, entry);
    }

    internal bool HasDiedSubscribers => HasAny(diedHandlers);
    internal bool HasHealedSubscribers => HasAny(healedHandlers);
    internal bool HasEffectSubscribers => HasAny(effectHandlers);

    bool HasAny<T>(List<HandlerEntry<T>> list)
    {
        lock (gate) return list.Count != 0;
    }

    internal void DispatchDied(PlayerDiedEvent value, Action<Exception> onError) =>
        DispatchTo(diedHandlers, value, onError);

    internal void DispatchHealed(PlayerHealedEvent value, Action<Exception> onError) =>
        DispatchTo(healedHandlers, value, onError);

    internal void DispatchEffect(EffectStateChangedEvent value, Action<Exception> onError) =>
        DispatchTo(effectHandlers, value, onError);

    void DispatchTo<T>(List<HandlerEntry<T>> list, T value, Action<Exception> onError)
    {
        HandlerEntry<T>[] snapshot;
        lock (gate)
        {
            if (list.Count == 0) return;
            snapshot = list.OrderByDescending(e => e.Priority).ThenBy(e => e.Sequence).ToArray();
        }
        foreach (var entry in snapshot)
        {
            try { entry.Handler(value); }
            catch (Exception error) { onError(error); }
        }
    }

    sealed class GenericSubscription<T>(PluginEventSubscriptions owner, List<HandlerEntry<T>> list, HandlerEntry<T> entry) : IDisposable
    {
        public void Dispose()
        {
            lock (owner.gate) list.Remove(entry);
        }
    }

    /// <summary>Notified (outside the gate) whenever damage subscription state changes.</summary>
    internal Action? DamageInterestChanged;

    sealed record PlayerEntry(Action<PlayerEvent> Handler, int Priority, long Sequence);

    sealed record Entry(Action<RoleChangedEvent> Handler, int Priority, long Sequence);

    public IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        Entry entry;
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            entry = new Entry(handler, priority, sequence++);
            roleChanged.Add(entry);
        }
        return new Subscription(this, entry);
    }

    public IDisposable PlayerAdded(Action<PlayerEvent> handler, int priority = 0) =>
        SubscribePlayer(playerAdded, handler, priority);

    public IDisposable PlayerJoined(Action<PlayerEvent> handler, int priority = 0) =>
        SubscribePlayer(playerJoined, handler, priority);

    public IDisposable PlayerLeaving(Action<PlayerEvent> handler, int priority = 0) =>
        SubscribePlayer(playerLeaving, handler, priority);

    IDisposable SubscribePlayer(List<PlayerEntry> list, Action<PlayerEvent> handler, int priority)
    {
        ArgumentNullException.ThrowIfNull(handler);
        PlayerEntry entry;
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            entry = new PlayerEntry(handler, priority, sequence++);
            list.Add(entry);
        }
        return new PlayerSubscription(this, list, entry);
    }

    internal bool HasPlayerSubscribers(int kind) =>
        kind switch
        {
            1 => HasAny(playerAdded),
            2 => HasAny(playerJoined),
            3 => HasAny(playerLeaving),
            _ => false,
        };

    bool HasAny(List<PlayerEntry> list)
    {
        lock (gate) return list.Count != 0;
    }

    internal void DispatchPlayer(int kind, PlayerEvent value, Action<Exception> onError)
    {
        var list = kind switch
        {
            1 => playerAdded,
            2 => playerJoined,
            3 => playerLeaving,
            _ => null,
        };
        if (list is null) return;
        PlayerEntry[] snapshot;
        lock (gate)
        {
            if (list.Count == 0) return;
            snapshot = list.OrderByDescending(e => e.Priority).ThenBy(e => e.Sequence).ToArray();
        }
        foreach (var entry in snapshot)
        {
            try { entry.Handler(value); }
            catch (Exception error) { onError(error); }
        }
    }

    public IDisposable BeforeDamage(Action<BeforeDamageEvent> handler, int priority = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        DamageEntry entry;
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            entry = new DamageEntry(handler, priority, sequence++);
            damageHandlers.Add(entry);
        }
        DamageInterestChanged?.Invoke();
        return new DamageSubscription(this, entry);
    }

    internal bool HasDamageSubscribers
    {
        get { lock (gate) return damageHandlers.Count != 0; }
    }

    internal void DispatchDamage(BeforeDamageEvent value, Action<Exception> onError)
    {
        DamageEntry[] snapshot;
        lock (gate)
        {
            if (damageHandlers.Count == 0) return;
            snapshot = damageHandlers.OrderByDescending(e => e.Priority).ThenBy(e => e.Sequence).ToArray();
        }
        foreach (var entry in snapshot)
        {
            try { entry.Handler(value); }
            catch (Exception error) { onError(error); }
        }
    }

    public IDisposable BeforeRoleChange(Action<BeforeRoleChangeEvent> handler, int priority = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        RoleChangeEntry entry;
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            entry = new RoleChangeEntry(handler, priority, sequence++);
            roleChangeHandlers.Add(entry);
        }
        DamageInterestChanged?.Invoke();
        return new RoleChangeSubscription(this, entry);
    }

    internal bool HasBeforeRoleSubscribers
    {
        get { lock (gate) return roleChangeHandlers.Count != 0; }
    }

    internal void DispatchBeforeRoleChange(BeforeRoleChangeEvent value, Action<Exception> onError)
    {
        RoleChangeEntry[] snapshot;
        lock (gate)
        {
            if (roleChangeHandlers.Count == 0) return;
            snapshot = roleChangeHandlers.OrderByDescending(e => e.Priority).ThenBy(e => e.Sequence).ToArray();
        }
        foreach (var entry in snapshot)
        {
            try { entry.Handler(value); }
            catch (Exception error) { onError(error); }
        }
    }

    sealed class RoleChangeSubscription(PluginEventSubscriptions owner, RoleChangeEntry entry) : IDisposable
    {
        public void Dispose()
        {
            bool removed;
            lock (owner.gate) removed = owner.roleChangeHandlers.Remove(entry);
            if (removed) owner.DamageInterestChanged?.Invoke();
        }
    }

    sealed class DamageSubscription(PluginEventSubscriptions owner, DamageEntry entry) : IDisposable
    {
        public void Dispose()
        {
            bool removed;
            lock (owner.gate) removed = owner.damageHandlers.Remove(entry);
            if (removed) owner.DamageInterestChanged?.Invoke();
        }
    }

    internal bool HasRoleChangedSubscribers
    {
        get { lock (gate) return roleChanged.Count != 0; }
    }

    internal void DispatchRoleChanged(RoleChangedEvent value, Action<Exception> onError)
    {
        Entry[] snapshot;
        lock (gate)
        {
            if (roleChanged.Count == 0) return;
            snapshot = roleChanged
                .OrderByDescending(e => e.Priority)
                .ThenBy(e => e.Sequence)
                .ToArray();
        }
        foreach (var entry in snapshot)
        {
            try { entry.Handler(value); }
            catch (Exception error) { onError(error); }
        }
    }

    internal void Clear()
    {
        lock (gate)
        {
            stopped = true;
            roleChanged.Clear();
            damageHandlers.Clear();
            roleChangeHandlers.Clear();
            playerAdded.Clear();
            playerJoined.Clear();
            playerLeaving.Clear();
            diedHandlers.Clear();
            healedHandlers.Clear();
            effectHandlers.Clear();
        }
        DamageInterestChanged?.Invoke();
    }

    sealed class PlayerSubscription(PluginEventSubscriptions owner, List<PlayerEntry> list, PlayerEntry entry) : IDisposable
    {
        public void Dispose()
        {
            lock (owner.gate) list.Remove(entry);
        }
    }

    sealed class Subscription(PluginEventSubscriptions owner, Entry entry) : IDisposable
    {
        public void Dispose()
        {
            lock (owner.gate) owner.roleChanged.Remove(entry);
        }
    }
}
