using SLForge.SDK.Features.Items;

namespace SLForge.SDK.Plugin;

/// <summary>
/// Custom item type registration, bound to the plugin instance/generation:
/// the owning plugin id is stamped as the registration owner, and every
/// registration is removed (destroying its live instances) on unload/reload.
/// </summary>
public partial interface IPluginCustomItems
{
    /// <summary>
    /// Registers a custom item type rendered with a vanilla appearance type
    /// (clients never see a custom enum). Type ids are single tokens of at
    /// most 128 bytes with no whitespace, control characters or path
    /// separators; they are unique server-wide across plugins. Registering
    /// an id that is already taken throws. Call from owner work queued with
    /// <c>RunOnServerAsync</c> after the first drain: the constructor and a
    /// synchronous startup <c>OnEnabled</c> run before the plugin id and the
    /// game API are published.
    /// </summary>
    CustomItemType Register(string id, ItemTypeId appearance);
}

internal sealed partial class PluginCustomItemRegistry : IPluginCustomItems
{
    readonly object gate = new();
    readonly Func<string> ownerId;
    readonly List<CustomItemType> entries = new();
    bool stopped;

    internal PluginCustomItemRegistry(Func<string> ownerId) => this.ownerId = ownerId;

    public CustomItemType Register(string id, ItemTypeId appearance)
    {
        SlForgeGame.CustomItemIdBytes(id, nameof(id));
        string owner = ownerId();
        if (string.IsNullOrEmpty(owner))
            throw new InvalidOperationException("Custom items require a plugin id: register from owner work queued with RunOnServerAsync after the first drain, not from the constructor or a synchronous startup OnEnabled");
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginCustomItems), "Plugin generation has unloaded");
            if (entries.Any(e => e.Id == id))
                throw new InvalidOperationException($"Custom item type '{id}' is already registered by this plugin");
        }
        if (!SlForgeGame.CustomItemRegister(id, appearance, owner, out ulong generation))
            throw new InvalidOperationException($"Custom item type '{id}' is already registered");
        var registration = new CustomItemType(id, appearance, generation, UnregisterHost);
        lock (gate) entries.Add(registration);
        return registration;
    }

    bool UnregisterHost(CustomItemType registration)
    {
        try
        {
            if (!SlForgeGame.CustomItemUnregisterType(registration.Id, registration.Generation))
            {
                registration.Detach();
                lock (gate) entries.Remove(registration);
                Unbind(registration);
                return false;
            }
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"SLForge custom item unregister '{registration.Id}': {error}");
            return false;
        }
        lock (gate) entries.Remove(registration);
        Unbind(registration);
        return true;
    }

    /// <summary>Stops the registry and detaches every live registration (later Dispose calls become no-ops). Returns how many registrations were live.</summary>
    internal int Clear()
    {
        lock (gate)
        {
            stopped = true;
            int count = entries.Count;
            foreach (var entry in entries) entry.Detach();
            entries.Clear();
            return count;
        }
    }
}
