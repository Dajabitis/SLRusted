using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed class GameHost
{
    private readonly NativeGameServices? nativeServices;
    private readonly ManagedServiceRegistry managedServices = new();

    public GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>> bind, Action<string, string, long> recordCost,
        Action<string, string, Exception> recordFailure)
        : this(bind ?? throw new ArgumentNullException(nameof(bind)), null, recordCost, recordFailure)
    {
    }

    private GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>>? bind, NativeGameServices? native,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure, bool fullRoutes = false)
    {
        nativeServices = native;
        // Capture configuration before plugin construction and keep it for this owner only.
        Routes = native is null ? GameRouteOptions.None : fullRoutes ? GameRouteOptions.All : CaptureRoutes();
        Plugins = new PluginManager<Plugin>(bind ?? BindNativeSession);
        if (native?.HasEventInterestPublisher == true)
            EventInterest = new GameEventInterest(Plugins, native, recordFailure);
        Notifications = new GameNotifications(Plugins, recordCost, recordFailure);
        OwnerWork = new OwnerWorkPump(Plugins, recordCost, recordFailure);
        Commands = new(Plugins);
    }

    private static GameRouteOptions CaptureRoutes() =>
        ReadRoute("SLFORGE_PRIVATE_GENERATOR_COHORT", GameRouteOptions.GeneratorCohort) |
        ReadRoute("SLFORGE_PRIVATE_FACILITY_COHORT", GameRouteOptions.FacilityCohort) |
        ReadRoute("SLFORGE_PRIVATE_BEFORE_DAMAGE", GameRouteOptions.BeforeDamage) |
        ReadRoute("SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE", GameRouteOptions.BeforeRoleChange) |
        ReadRoute("SLFORGE_PRIVATE_ROUND_COHORT", GameRouteOptions.RoundCohort) |
        ReadRoute("SLFORGE_PRIVATE_PLAYER_ARRIVAL", GameRouteOptions.Arrival) |
        ReadRoute("SLFORGE_PRIVATE_FACILITY_PROPS_POST", GameRouteOptions.FacilityPropsPost) |
        ReadRoute("SLFORGE_PRIVATE_SCP049_RESURRECTION_POST", GameRouteOptions.Scp049ResurrectionPost) |
        ReadRoute("SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME", GameRouteOptions.Scp914ItemOutcome) |
        ReadRoute("SLFORGE_PRIVATE_SCP914_POST", GameRouteOptions.Scp914Post) |
        ReadRoute("SLFORGE_PRIVATE_VOICE_OBSERVATIONS", GameRouteOptions.VoiceObservations) |
        ReadRoute("SLFORGE_PRIVATE_FIREARM_FIRE_POST", GameRouteOptions.FirearmFirePost) |
        ReadRoute("SLFORGE_PRIVATE_THROWN_GRENADE_POST", GameRouteOptions.ThrownGrenadePost) |
        ReadRoute("SLFORGE_PRIVATE_CASSIE_RADIO_POST", GameRouteOptions.CassieRadioPost) |
        ReadRoute("SLFORGE_PRIVATE_STOCK_ITEM_POST", GameRouteOptions.StockItemPost) |
        ReadRoute("SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST", GameRouteOptions.LocalObservationsPost) |
        ReadRoute("SLFORGE_PRIVATE_ROUND_OBSERVATIONS", GameRouteOptions.RoundObservations) |
        ReadRoute("SLFORGE_PRIVATE_PLAYER_TRANSITIONS", GameRouteOptions.PlayerTransitions) |
        ReadRoute("SLFORGE_PRIVATE_SESSION_OBSERVATIONS", GameRouteOptions.SessionObservations) |
        ReadRoute("SLFORGE_PRIVATE_PLAYER_LEAVING", GameRouteOptions.PlayerLeaving) |
        ReadRoute("SLFORGE_PRIVATE_CONNECTION_STATE_POST", GameRouteOptions.ConnectionStatePost) |
        ReadRoute("SLFORGE_PRIVATE_STOCK_EFFECT_STATE", GameRouteOptions.StockEffectState) |
        ReadRoute("SLFORGE_PRIVATE_HANDCUFF_POST", GameRouteOptions.HandcuffPost) |
        ReadRoute("SLFORGE_PRIVATE_INTERCOM_POST", GameRouteOptions.IntercomPost) |
        ReadRoute("SLFORGE_PRIVATE_WARHEAD_POST", GameRouteOptions.WarheadPost) |
        ReadRoute("SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK", GameRouteOptions.CustomEffectTick) |
        ReadRoute("SLFORGE_PRIVATE_CUSTOM_EFFECT_POST", GameRouteOptions.CustomEffectPost) |
        ReadRoute("SLFORGE_PRIVATE_ITEM_USE_COMPLETED", GameRouteOptions.ItemUseCompleted) |
        ReadRoute("SLFORGE_PRIVATE_INVENTORY_STATE_POST", GameRouteOptions.InventoryStatePost) |
        ReadRoute("SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST", GameRouteOptions.ItemLifecyclePost) |
        ReadRoute("SLFORGE_PRIVATE_POCKET_POST", GameRouteOptions.PocketPost) |
        ReadRoute("SLFORGE_PRIVATE_CONNECTION_OPENING", GameRouteOptions.ConnectionOpening) |
        ReadRoute("SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT", GameRouteOptions.BeforeCustomEffect) |
        ReadRoute("SLFORGE_PRIVATE_PLAYER_OUTCOME_POST", GameRouteOptions.PlayerOutcomePost);

    private static GameRouteOptions ReadRoute(string variable, GameRouteOptions route) =>
        Environment.GetEnvironmentVariable(variable) == "1" ? route : GameRouteOptions.None;

    private IPluginSession<Plugin> BindNativeSession(PluginGeneration generation, Type type) =>
        ManagedNotificationSession.Bind(generation, type, nativeServices, EventInterest, managedServices, Policies);

    /// <summary>Bind the trusted provider's immutable table and opaque game token on its owner thread.</summary>
    /// <remarks>Reads end at RevokeNativeReads. An event-interest publisher lives until its event owner retires. Only this call needs the table bytes.</remarks>
    public static unsafe GameHost WithNativeReads(nint gameToken, void* table, nuint availableBytes,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure) =>
        WithNativeReads(gameToken, table, availableBytes, recordCost, recordFailure, fullRoutes: false);

    internal static unsafe GameHost WithNativeReads(nint gameToken, void* table, nuint availableBytes,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure, bool fullRoutes)
    {
        var native = new NativeGameServices(gameToken, table, availableBytes);
        return new GameHost(null, native, recordCost, recordFailure, fullRoutes);
    }

    /// <summary>Stop plugin reads before the native owner releases its services. Notifications remain separate.</summary>
    public void RevokeNativeReads() => nativeServices?.Revoke();

    public PluginManager<Plugin> Plugins { get; }
    public GameNotifications Notifications { get; }
    internal GameEventInterest? EventInterest { get; }
    internal GameRouteOptions Routes { get; }
    internal OwnerWorkPump OwnerWork { get; }
    internal GameCommandDispatcher Commands { get; }
    internal ManagedServiceRegistry ManagedServices => managedServices;
    internal GamePolicyRegistry? Policies { get; set; }
}
