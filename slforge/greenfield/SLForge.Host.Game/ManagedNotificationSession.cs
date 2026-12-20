using System.Runtime.ExceptionServices;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

/// <summary>Concrete session for SDK notifications when native service/game tables are not installed.</summary>
public sealed class ManagedNotificationSession : IPluginSession<Plugin>
{
    private readonly PluginGeneration owner;
    private readonly Type entryType;
    private readonly NativeGameServices? nativeServices;
    private Plugin? plugin;
    private bool enteredEnable;
    private bool enabled;

    private ManagedNotificationSession(PluginGeneration owner, Type entryType, NativeGameServices? nativeServices)
    {
        this.owner = owner;
        this.entryType = entryType;
        this.nativeServices = nativeServices;
    }

    public bool IsRetired { get; private set; }

    public static IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType) => Bind(generation, entryType, null);

    internal static unsafe IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType, NativeGameServices? nativeServices)
    {
        if (Volatile.Read(ref SlForgeGame.ApiReady) != 0 || SlForgeNative.Call != null || SlForgeNative.Drain != null)
            throw new InvalidOperationException("This session cannot own native game or service registrations.");
        if (!typeof(Plugin).IsAssignableFrom(entryType) || entryType.IsAbstract ||
            entryType.ContainsGenericParameters || entryType.GetConstructor(Type.EmptyTypes) is null)
            throw new InvalidDataException("A concrete SDK plugin with a public parameterless constructor is required.");
        return new ManagedNotificationSession(generation, entryType, nativeServices);
    }

    public Plugin Enable()
    {
        object? previous = SlForgeNative.SubscriptionTag;
        try
        {
            SlForgeNative.SubscriptionTag = owner;
            plugin = (Plugin)(Activator.CreateInstance(entryType) ?? throw new InvalidOperationException("No plugin instance."));
            plugin.Id = owner.Id;
            if (owner.Storage is { } storage)
            {
                plugin.ConfigurationDirectory = storage.Configuration;
                plugin.DataDirectory = storage.Data;
            }
            plugin.Attach(new ManagedContext(plugin, nativeServices?.ForGeneration(plugin.LifetimeToken) ?? default));
            enteredEnable = true;
            plugin.OnEnabled();
            enabled = true;
            return plugin;
        }
        finally { SlForgeNative.SubscriptionTag = previous; }
    }

    public void Retire()
    {
        if (IsRetired) return;
        Exception? shutdownFailure = null;
        object? previous = SlForgeNative.SubscriptionTag;
        try
        {
            SlForgeNative.SubscriptionTag = owner;
            if (plugin is not null)
            {
                plugin.OwnerWork.Stop();
                plugin.CancelLifetime();
                if (!enabled)
                {
                    plugin.ClearEventSubscriptions();
                    plugin.ClearCommandRegistrations();
                }
                if (enteredEnable) plugin.OnDisabled();
            }
        }
        catch (Exception failure) { shutdownFailure = failure; }
        finally { SlForgeNative.SubscriptionTag = previous; }

        try
        {
            SlForgeNative.RemoveHandlersTagged(owner);
            int objects = PluginObjectTracker.DestroyTagged(owner);
            int items = 0, effects = 0;
            if (plugin is not null)
            {
                plugin.ClearEventSubscriptions();
                plugin.ClearCommandRegistrations();
                items = plugin.ClearCustomItemRegistrations();
                effects = plugin.ClearCustomEffectRegistrations();
            }
            if (objects != 0 || items != 0 || effects != 0)
                throw new InvalidOperationException("Native resources were found in a managed-only generation; retirement is not confirmed.");
            plugin = null;
            IsRetired = true;
        }
        catch (Exception cleanup) when (shutdownFailure is not null) { throw new AggregateException(shutdownFailure, cleanup); }
        if (shutdownFailure is not null) ExceptionDispatchInfo.Capture(shutdownFailure).Throw();
    }

    private sealed class ManagedContext(Plugin plugin, PlayerViews views) : IModuleContext
    {
        public PlayerViews PlayerViews => views;
        public IPluginEvents Events => plugin.Events;
        public IPluginCommands Commands => plugin.Commands;
        public IServiceAccess Services => throw new NotSupportedException("Service publication is not available in a notification-only host.");
    }
}
