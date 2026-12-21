using System.Runtime.ExceptionServices;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SLForge.Host.Game;

/// <summary>Concrete session for SDK notifications when native service/game tables are not installed.</summary>
public sealed class ManagedNotificationSession : IPluginSession<Plugin>
{
    private readonly PluginGeneration owner;
    private readonly Type entryType;
    private readonly NativeGameServices? nativeServices;
    private readonly GameEventInterest? interest;
    private readonly ManagedServiceRegistry.Scope services;
    private Plugin? plugin;
    private bool retirementStarted;
    private bool managedCleanupFinished;
    private bool nativeResourcesUnconfirmed;
    private bool interestNeedsRetry;
    private bool enteredEnable;
    private bool enabled;

    private ManagedNotificationSession(PluginGeneration owner, Type entryType, NativeGameServices? nativeServices,
        GameEventInterest? interest, ManagedServiceRegistry registry)
    {
        this.interest = interest;
        this.owner = owner;
        this.entryType = entryType;
        this.nativeServices = nativeServices;
        services = registry.Bind(owner);
    }

    public bool IsRetired => managedCleanupFinished && !nativeResourcesUnconfirmed && (!interestNeedsRetry || interest!.IsSynchronized);

    public static IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType) =>
        Bind(generation, entryType, null, null, new ManagedServiceRegistry());

    internal static unsafe IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType,
        NativeGameServices? nativeServices, GameEventInterest? interest, ManagedServiceRegistry registry)
    {
        if (Volatile.Read(ref SlForgeGame.ApiReady) != 0 || SlForgeNative.Call != null || SlForgeNative.Drain != null)
            throw new InvalidOperationException("This session cannot own native game or service registrations.");
        if (!typeof(Plugin).IsAssignableFrom(entryType) || entryType.IsAbstract ||
            entryType.ContainsGenericParameters || entryType.GetConstructor(Type.EmptyTypes) is null)
            throw new InvalidDataException("A concrete SDK plugin with a public parameterless constructor is required.");
        return new ManagedNotificationSession(generation, entryType, nativeServices, interest, registry);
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
            plugin.Attach(new ManagedContext(plugin, nativeServices?.ForGeneration(plugin.LifetimeToken) ?? default,
                nativeServices?.ForGenerationReads(plugin.LifetimeToken, owner) ?? default, services));
            interest?.BeginEnable(plugin);
            enteredEnable = true;
            services.Registering = true;
            try { plugin.OnEnabled(); }
            finally { services.Registering = false; }
            interest?.FinishEnable(plugin);
            enabled = true;
            return plugin;
        }
        finally { SlForgeNative.SubscriptionTag = previous; }
    }

    public void Retire()
    {
        if (retirementStarted)
        {
            RetryRetirement();
            return;
        }
        retirementStarted = true;
        Exception? interestFailure = null;
        Exception? shutdownFailure = null;
        if (plugin is not null && interest is not null)
        {
            try { interest.Forget(plugin); }
            catch (Exception failure)
            {
                interestFailure = failure;
                interestNeedsRetry = true;
            }
        }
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
            CleanOwnedResources();
        }
        catch (Exception cleanup) when (interestFailure is not null || shutdownFailure is not null)
        {
            throw new AggregateException(new[] { interestFailure, shutdownFailure, cleanup }.OfType<Exception>());
        }
        if (interestFailure is not null && shutdownFailure is not null) throw new AggregateException(interestFailure, shutdownFailure);
        if ((interestFailure ?? shutdownFailure) is { } failureToReport) ExceptionDispatchInfo.Capture(failureToReport).Throw();
    }

    public void RetryRetirement()
    {
        // The owner retries publication separately. Never invoke plugin shutdown a second time.
        if (retirementStarted && !managedCleanupFinished) CleanOwnedResources();
    }

    private void CleanOwnedResources()
    {
        services.Retire();
        SlForgeNative.RemoveHandlersTagged(owner);
        // A sweep may remove tracking without proving a native unregister. Keep that refusal across retries.
        nativeResourcesUnconfirmed |= PluginObjectTracker.DestroyTagged(owner) != 0;
        if (plugin is not null)
        {
            plugin.ClearEventSubscriptions();
            plugin.ClearCommandRegistrations();
            nativeResourcesUnconfirmed |= plugin.ClearCustomItemRegistrations() != 0;
            nativeResourcesUnconfirmed |= plugin.ClearCustomEffectRegistrations() != 0;
        }
        managedCleanupFinished = true;
        if (nativeResourcesUnconfirmed)
            throw new InvalidOperationException("Native resources were found in a managed-only generation; retirement is not confirmed.");
        plugin = null;
    }

    private sealed class ManagedContext(Plugin plugin, PlayerViews views, OwnerGameReads reads, IServiceAccess services) : IModuleContext
    {
        public PlayerViews PlayerViews => views;
        public OwnerGameReads GameReads => reads;
        public IPluginEvents Events => plugin.Events;
        public IPluginCommands Commands => plugin.Commands;
        public IServiceAccess Services => services;
    }
}
