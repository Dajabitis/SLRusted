using SLForge.SDK.Features.Effects;

namespace SLForge.SDK.Plugin;

/// <summary>
/// Custom effect type registration, bound to the plugin instance/generation:
/// the owning plugin id is stamped as the registration owner, and every
/// registration is removed on unload/reload (removing live instances).
/// </summary>
public partial interface IPluginCustomEffects
{
    /// <summary>
    /// Registers a server-only custom effect type with a periodic tick
    /// interval (0.05..60 seconds; ticks drive the registered behavior
    /// while instances are live). Type ids are single tokens of at most 128
    /// bytes with no whitespace, control characters or path separators;
    /// they are unique server-wide across plugins. Call from owner work
    /// queued with <c>RunOnServerAsync</c> after the first drain.
    /// </summary>
    CustomEffectType Register(string id, float tickIntervalSeconds);

    /// <summary>Apply a new independent stack. Use TryUpdateParams on a live handle to refresh it.</summary>
    bool TryApply(Player player, string typeId, float intensity, float durationSeconds,
        out CustomEffectInstance instance, string state = "");

    /// <summary>Compatibility overload for effects using the native healing rate.</summary>
    bool TryApply(Player player, string typeId, float intensity, float durationSeconds,
        float healPerSecond, string state, out CustomEffectInstance instance);

    CustomEffectInstance Apply(Player player, string typeId, float intensity,
        float durationSeconds, float healPerSecond = 0, string state = "");

    IReadOnlyList<CustomEffectInstance> GetInstances(Player player, string typeId);
}

internal sealed partial class PluginCustomEffectRegistry : IPluginCustomEffects
{
    readonly object gate = new();
    readonly Func<string> ownerId;
    readonly List<CustomEffectType> entries = new();
    bool stopped;

    internal PluginCustomEffectRegistry(Func<string> ownerId) => this.ownerId = ownerId;

    void ThrowIfStopped()
    {
        lock (gate) ObjectDisposedException.ThrowIf(stopped, this);
    }

    public bool TryApply(Player player, string typeId, float intensity, float durationSeconds,
        out CustomEffectInstance instance, string state = "") =>
        TryApply(player, typeId, intensity, durationSeconds, 0, state, out instance);

    public bool TryApply(Player player, string typeId, float intensity, float durationSeconds,
        float healPerSecond, string state, out CustomEffectInstance instance)
    {
        ThrowIfStopped();
        return Features.Effects.CustomEffects.TryApply(player, typeId, intensity, durationSeconds,
            healPerSecond, state, out instance);
    }

    public CustomEffectInstance Apply(Player player, string typeId, float intensity,
        float durationSeconds, float healPerSecond = 0, string state = "")
    {
        ThrowIfStopped();
        return Features.Effects.CustomEffects.Apply(player, typeId, intensity, durationSeconds, healPerSecond, state);
    }

    public IReadOnlyList<CustomEffectInstance> GetInstances(Player player, string typeId)
    {
        ThrowIfStopped();
        return Features.Effects.CustomEffects.GetInstances(player, typeId);
    }

    public CustomEffectType Register(string id, float tickIntervalSeconds)
    {
        SlForgeGame.CustomItemIdBytes(id, nameof(id));
        string owner = ownerId();
        if (string.IsNullOrEmpty(owner))
            throw new InvalidOperationException("Custom effects require a plugin id: register from owner work queued with RunOnServerAsync after the first drain, not from the constructor or a synchronous startup OnEnabled");
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginCustomEffects), "Plugin generation has unloaded");
            if (entries.Any(e => e.Id == id))
                throw new InvalidOperationException($"Custom effect type '{id}' is already registered by this plugin");
        }
        if (!SlForgeGame.CustomEffectRegister(id, owner, tickIntervalSeconds, out ulong generation))
            throw new InvalidOperationException($"Custom effect type '{id}' is already registered");
        var registration = new CustomEffectType(id, generation, tickIntervalSeconds, UnregisterHost);
        lock (gate) entries.Add(registration);
        return registration;
    }

    bool UnregisterHost(CustomEffectType registration)
    {
        try
        {
            if (!SlForgeGame.CustomEffectUnregisterType(registration.Id, registration.Generation))
            {
                // A stale type may have been replaced by another owner.
                registration.Detach();
                lock (gate) entries.Remove(registration);
                Unbind(registration);
                return false;
            }
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"SLForge custom effect unregister '{registration.Id}': {error}");
            return false;
        }
        lock (gate) entries.Remove(registration);
        Unbind(registration);
        return true;
    }

    /// <summary>Stops the registry and detaches every live registration. Returns how many were live.</summary>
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
