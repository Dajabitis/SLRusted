using System.Runtime.ExceptionServices;
using SLForge.Host.Loader;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SLForge.Host.Game;

/// <summary>Owns the SDK state and subscriptions of one loaded plugin generation.</summary>
public sealed class ManagedNotificationSession : IPluginSession<Plugin>
{
    private readonly PluginGeneration owner;
    private readonly Type entryType;
    private readonly NativeGameServices? nativeServices;
    private readonly GameEventInterest? interest;
    private readonly ManagedServiceRegistry.Scope services;
    private readonly GamePolicyRegistry? policies;
    private readonly NextGenPluginRegistration? nextGenRegistration;
    private Plugin? plugin;
    private bool retirementStarted;
    private bool managedCleanupFinished;
    private bool pendingCustomItems;
    private bool pendingCustomEffects;
    private bool interestNeedsRetry;
    private bool enteredEnable;
    private bool enabled;

    private ManagedNotificationSession(PluginGeneration owner, Type entryType, NativeGameServices? nativeServices,
        GameEventInterest? interest, ManagedServiceRegistry registry, GamePolicyRegistry? policies,
        ProposalOnlyBeforeDamageBridge? nextGenBeforeDamage, NextGenAfterDamageDispatcher? nextGenAfterDamage)
    {
        this.interest = interest;
        this.owner = owner;
        this.entryType = entryType;
        this.nativeServices = nativeServices;
        services = registry.Bind(owner);
        this.policies = policies;
        if (nextGenBeforeDamage is not null || nextGenAfterDamage is not null)
            nextGenRegistration = new NextGenPluginRegistration(owner.Id, owner.Number, nextGenBeforeDamage, nextGenAfterDamage);
    }

    public bool IsRetired => managedCleanupFinished && (!interestNeedsRetry || interest!.IsSynchronized);

    public static IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType) =>
        Bind(generation, entryType, null, null, new ManagedServiceRegistry());

    internal static IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType,
        NativeGameServices? nativeServices, GameEventInterest? interest, ManagedServiceRegistry registry,
        GamePolicyRegistry? policies = null, ProposalOnlyBeforeDamageBridge? nextGenBeforeDamage = null,
        NextGenAfterDamageDispatcher? nextGenAfterDamage = null)
    {
        if (!typeof(Plugin).IsAssignableFrom(entryType) || entryType.IsAbstract ||
            entryType.ContainsGenericParameters || entryType.GetConstructor(Type.EmptyTypes) is null)
            throw new InvalidDataException("A concrete SDK plugin with a public parameterless constructor is required.");
        return new ManagedNotificationSession(generation, entryType, nativeServices, interest, registry, policies,
            nextGenBeforeDamage, nextGenAfterDamage);
    }

    public Plugin Enable()
    {
        object? previous = SlForgeNative.SubscriptionTag;
        try
        {
            SlForgeNative.SubscriptionTag = owner;
            NegotiatedService.BeginScope(owner);
            plugin = (Plugin)(Activator.CreateInstance(entryType) ?? throw new InvalidOperationException("No plugin instance."));
            plugin.Id = owner.Id;
            if (owner.Storage is { } storage)
            {
                plugin.ConfigurationDirectory = storage.Configuration;
                plugin.DataDirectory = storage.Data;
                // configs/<port>/<plugin>: every port and plugin shares the file in configs.
                if (Path.GetDirectoryName(Path.GetDirectoryName(storage.Configuration)) is { } configs)
                    PluginPermissions.Use(Path.Combine(configs, PluginPermissions.FileName));
            }
            plugin.Attach(new ManagedContext(plugin, nativeServices?.ForGeneration(plugin.LifetimeToken) ?? default,
                nativeServices?.ForGenerationReads(plugin.LifetimeToken, owner) ?? default, services));
            PluginObjectTracker.BeginPointLightScope(owner);
            SceneObject.BindPlugin(owner, plugin.Events);
            interest?.BeginEnable(plugin);
            enteredEnable = true;
            services.Registering = true;
            try
            {
                plugin.RegisterCommandHandlers();
                if (nextGenRegistration is not null)
                    services.Register<INextGenPluginRegistration>(nextGenRegistration);
                if (policies is null) plugin.OnEnabled();
                else policies.Enable(owner, plugin);
            }
            finally { services.Registering = false; }
            interest?.FinishEnable(plugin);
            policies?.SetActive(owner, true);
            services.Active = true;
            enabled = true;
            Greenfield.Game.GameIngress.LogEnabled(plugin);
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
        services.Retire();
        policies?.SetActive(owner, false);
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
            SceneObject.Retire(owner);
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
        object? previous = SlForgeNative.SubscriptionTag;
        try
        {
            SlForgeNative.SubscriptionTag = owner;
            policies?.Retire(owner);
            NegotiatedService.RetireScope(owner);
            SlForgeNative.RemoveHandlersTagged(owner);
            if (plugin is not null)
            {
                plugin.ClearEventSubscriptions();
                plugin.ClearCommandRegistrations();
                pendingCustomItems |= plugin.ClearCustomItemRegistrations() != 0;
                pendingCustomEffects |= plugin.ClearCustomEffectRegistrations() != 0;
                plugin = null;
            }
            if (pendingCustomItems)
            {
                SlForgeGame.CustomItemUnregisterOwner(owner.Id);
                pendingCustomItems = false;
            }
            if (pendingCustomEffects)
            {
                SlForgeGame.CustomEffectUnregisterOwner(owner.Id);
                pendingCustomEffects = false;
            }
            PluginObjectTracker.RetirePointLightScope(owner);
            PluginObjectTracker.RetireTagged(owner);
            nextGenRegistration?.Dispose();
            managedCleanupFinished = true;
        }
        finally { SlForgeNative.SubscriptionTag = previous; }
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
