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
    private readonly bool generatorCohortEnabled;
    private readonly bool facilityCohortEnabled;
    private readonly bool beforeDamageEnabled;
    private readonly bool roundCohortEnabled;
    private readonly bool arrivalEnabled;
    private readonly bool scp914PostEnabled;
    private readonly bool itemLifecyclePostEnabled;
    private readonly bool pocketPostEnabled;
    private readonly bool connectionStatePostEnabled;
    private readonly bool stockEffectStateEnabled;
    private readonly bool handcuffPostEnabled;
    private readonly bool intercomPostEnabled;
    private readonly bool warheadPostEnabled;
    private readonly bool customEffectPostEnabled;
    private readonly bool itemUseCompletedEnabled;
    private readonly bool inventoryStatePostEnabled;
    private readonly bool connectionOpeningEnabled;
    private readonly bool beforeCustomEffectEnabled;
    private readonly bool playerOutcomePostEnabled;
    private Plugin? plugin;
    private bool cleaned;
    private bool interestNeedsRetry;
    private bool enteredEnable;
    private bool enabled;

    private ManagedNotificationSession(PluginGeneration owner, Type entryType, NativeGameServices? nativeServices, GameEventInterest? interest, bool generatorCohortEnabled = false, bool facilityCohortEnabled = false, bool beforeDamageEnabled = false, bool roundCohortEnabled = false, bool arrivalEnabled = false, bool scp914PostEnabled = false, bool itemLifecyclePostEnabled = false, bool pocketPostEnabled = false, bool connectionOpeningEnabled = false, bool inventoryStatePostEnabled = false, bool itemUseCompletedEnabled = false, bool beforeCustomEffectEnabled = false, bool warheadPostEnabled = false, bool intercomPostEnabled = false, bool customEffectPostEnabled = false, bool playerOutcomePostEnabled = false, bool handcuffPostEnabled = false, bool stockEffectStateEnabled = false, bool connectionStatePostEnabled = false)
    {
        this.interest = interest;
        this.playerOutcomePostEnabled = playerOutcomePostEnabled;
        this.beforeCustomEffectEnabled = beforeCustomEffectEnabled;
        this.connectionOpeningEnabled = connectionOpeningEnabled;
        this.generatorCohortEnabled = generatorCohortEnabled;
        this.facilityCohortEnabled = facilityCohortEnabled;
        this.beforeDamageEnabled = beforeDamageEnabled;
        this.roundCohortEnabled = roundCohortEnabled;
        this.connectionStatePostEnabled = connectionStatePostEnabled;
        this.stockEffectStateEnabled = stockEffectStateEnabled;
        this.handcuffPostEnabled = handcuffPostEnabled;
        this.intercomPostEnabled = intercomPostEnabled;
        this.warheadPostEnabled = warheadPostEnabled;
        this.customEffectPostEnabled = customEffectPostEnabled;
        this.itemUseCompletedEnabled = itemUseCompletedEnabled;
        this.inventoryStatePostEnabled = inventoryStatePostEnabled;
        this.arrivalEnabled = arrivalEnabled;
        this.scp914PostEnabled = scp914PostEnabled;
        this.itemLifecyclePostEnabled = itemLifecyclePostEnabled;
        this.pocketPostEnabled = pocketPostEnabled;
        this.owner = owner;
        this.entryType = entryType;
        this.nativeServices = nativeServices;
    }

    public bool IsRetired => cleaned && (!interestNeedsRetry || interest!.IsSynchronized);

    public static IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType) => Bind(generation, entryType, null, null);

    internal static unsafe IPluginSession<Plugin> Bind(PluginGeneration generation, Type entryType,
        NativeGameServices? nativeServices, GameEventInterest? interest, bool generatorCohortEnabled = false, bool facilityCohortEnabled = false, bool beforeDamageEnabled = false, bool roundCohortEnabled = false, bool arrivalEnabled = false, bool scp914PostEnabled = false, bool itemLifecyclePostEnabled = false, bool pocketPostEnabled = false, bool connectionOpeningEnabled = false, bool inventoryStatePostEnabled = false, bool itemUseCompletedEnabled = false, bool beforeCustomEffectEnabled = false, bool warheadPostEnabled = false, bool intercomPostEnabled = false, bool customEffectPostEnabled = false, bool playerOutcomePostEnabled = false, bool handcuffPostEnabled = false, bool stockEffectStateEnabled = false, bool connectionStatePostEnabled = false)
    {
        if (Volatile.Read(ref SlForgeGame.ApiReady) != 0 || SlForgeNative.Call != null || SlForgeNative.Drain != null)
            throw new InvalidOperationException("This session cannot own native game or service registrations.");
        if (!typeof(Plugin).IsAssignableFrom(entryType) || entryType.IsAbstract ||
            entryType.ContainsGenericParameters || entryType.GetConstructor(Type.EmptyTypes) is null)
            throw new InvalidDataException("A concrete SDK plugin with a public parameterless constructor is required.");
        return new ManagedNotificationSession(generation, entryType, nativeServices, interest, generatorCohortEnabled, facilityCohortEnabled, beforeDamageEnabled, roundCohortEnabled, arrivalEnabled, scp914PostEnabled, itemLifecyclePostEnabled, pocketPostEnabled, connectionOpeningEnabled, inventoryStatePostEnabled, itemUseCompletedEnabled, beforeCustomEffectEnabled, warheadPostEnabled, intercomPostEnabled, customEffectPostEnabled, playerOutcomePostEnabled, handcuffPostEnabled, stockEffectStateEnabled, connectionStatePostEnabled);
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
                nativeServices?.ForGenerationReads(plugin.LifetimeToken, owner) ?? default));
            if (generatorCohortEnabled)
                plugin.BindGeneratorLegacy();
            if (facilityCohortEnabled) plugin.BindFacilityLegacy();
            if (beforeDamageEnabled) plugin.BindBeforeDamageLegacy();
            if (roundCohortEnabled) plugin.BindRoundLegacy();
            if (arrivalEnabled) plugin.BindArrivalLegacy();
            if (scp914PostEnabled) plugin.BindScp914PostLegacy();
            if (connectionStatePostEnabled) plugin.BindConnectionStatePostLegacy();
            if (stockEffectStateEnabled) plugin.BindStockEffectStateLegacy();
            if (handcuffPostEnabled) plugin.BindHandcuffPostLegacy();
            if (intercomPostEnabled) plugin.BindIntercomPostLegacy();
            if (warheadPostEnabled) plugin.BindWarheadPostLegacy();
            if (customEffectPostEnabled) plugin.BindCustomEffectPostLegacy();
            if (itemUseCompletedEnabled) plugin.BindItemUseCompletedLegacy();
            if (inventoryStatePostEnabled) plugin.BindInventoryStatePostLegacy();
            if (itemLifecyclePostEnabled) plugin.BindItemLifecyclePostLegacy();
            if (pocketPostEnabled) plugin.BindPocketPostLegacy();
            if (connectionOpeningEnabled) plugin.BindConnectionOpeningLegacy();
            if (beforeCustomEffectEnabled) plugin.BindBeforeCustomEffectLegacy();
            if (playerOutcomePostEnabled) plugin.BindPlayerOutcomeLegacy();
            interest?.BeginEnable(plugin);
            enteredEnable = true;
            plugin.OnEnabled();
            interest?.FinishEnable(plugin);
            enabled = true;
            return plugin;
        }
        finally { SlForgeNative.SubscriptionTag = previous; }
    }

    public void Retire()
    {
        if (cleaned) return;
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
            cleaned = true;
        }
        catch (Exception cleanup) when (interestFailure is not null || shutdownFailure is not null)
        {
            throw new AggregateException(new[] { interestFailure, shutdownFailure, cleanup }.OfType<Exception>());
        }
        if (interestFailure is not null && shutdownFailure is not null) throw new AggregateException(interestFailure, shutdownFailure);
        if ((interestFailure ?? shutdownFailure) is { } failureToReport) ExceptionDispatchInfo.Capture(failureToReport).Throw();
    }

    private sealed class ManagedContext(Plugin plugin, PlayerViews views, OwnerGameReads reads) : IModuleContext
    {
        public PlayerViews PlayerViews => views;
        public OwnerGameReads GameReads => reads;
        public IPluginEvents Events => plugin.Events;
        public IPluginCommands Commands => plugin.Commands;
        public IServiceAccess Services => throw new NotSupportedException("Service publication is not available in a notification-only host.");
    }
}
