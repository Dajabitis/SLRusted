namespace SLForge.SDK;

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
}

internal sealed class PluginEventSubscriptions : IPluginEvents
{
    readonly object gate = new();
    readonly List<Entry> roleChanged = new();
    long sequence;

    sealed record Entry(Action<RoleChangedEvent> Handler, int Priority, long Sequence);

    public IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        Entry entry;
        lock (gate)
        {
            entry = new Entry(handler, priority, sequence++);
            roleChanged.Add(entry);
        }
        return new Subscription(this, entry);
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
        lock (gate) roleChanged.Clear();
    }

    sealed class Subscription(PluginEventSubscriptions owner, Entry entry) : IDisposable
    {
        public void Dispose()
        {
            lock (owner.gate) owner.roleChanged.Remove(entry);
        }
    }
}
