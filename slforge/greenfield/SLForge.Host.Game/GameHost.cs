using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed class GameHost
{
    private readonly NativeGameServices? nativeServices;

    public GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>> bind, Action<string, string, long> recordCost,
        Action<string, string, Exception> recordFailure)
        : this(bind ?? throw new ArgumentNullException(nameof(bind)), null, recordCost, recordFailure)
    {
    }

    private GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>>? bind, NativeGameServices? native,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure)
    {
        nativeServices = native;
        // Capture configuration before plugin construction and keep it for this owner only.
        GeneratorCohortEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_GENERATOR_COHORT") == "1";
        FacilityCohortEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_FACILITY_COHORT") == "1";
        BeforeDamageEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_BEFORE_DAMAGE") == "1";
        BeforeRoleChangeEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE") == "1";
        RoundCohortEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_ROUND_COHORT") == "1";
        ArrivalEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_PLAYER_ARRIVAL") == "1";
        FacilityPropsPostEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_FACILITY_PROPS_POST") == "1";
        Scp049ResurrectionPostEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_SCP049_RESURRECTION_POST") == "1";
        Scp914ItemOutcomeEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_SCP914_ITEM_OUTCOME") == "1";
        Scp914PostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_SCP914_POST") == "1";
        VoiceObservationsEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_VOICE_OBSERVATIONS") == "1";
        FirearmFirePostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_FIREARM_FIRE_POST") == "1";
        ThrownGrenadePostEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_THROWN_GRENADE_POST") == "1";
        CassieRadioPostEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_CASSIE_RADIO_POST") == "1";
        StockItemPostEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_STOCK_ITEM_POST") == "1";
        LocalObservationsPostEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST") == "1";
        RoundObservationsEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_ROUND_OBSERVATIONS") == "1";
        PlayerTransitionsEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_PLAYER_TRANSITIONS") == "1";
        SessionObservationsEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_SESSION_OBSERVATIONS") == "1";
        PlayerLeavingEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_PLAYER_LEAVING") == "1";
        ConnectionStatePostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_CONNECTION_STATE_POST") == "1";
        StockEffectStateEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_STOCK_EFFECT_STATE") == "1";
        HandcuffPostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_HANDCUFF_POST") == "1";
        IntercomPostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_INTERCOM_POST") == "1";
        WarheadPostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_WARHEAD_POST") == "1";
        CustomEffectTickEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_CUSTOM_EFFECT_TICK") == "1";
        CustomEffectPostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_CUSTOM_EFFECT_POST") == "1";
        ItemUseCompletedEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_ITEM_USE_COMPLETED") == "1";
        InventoryStatePostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_INVENTORY_STATE_POST") == "1";
        ItemLifecyclePostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_ITEM_LIFECYCLE_POST") == "1";
        PocketPostEnabled = native is not null && Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_POCKET_POST") == "1";
        ConnectionOpeningEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_CONNECTION_OPENING") == "1";
        BeforeCustomEffectEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_BEFORE_CUSTOM_EFFECT") == "1";
        PlayerOutcomePostEnabled = native is not null &&
            Environment.GetEnvironmentVariable("SLFORGE_PRIVATE_PLAYER_OUTCOME_POST") == "1";
        Plugins = new PluginManager<Plugin>(bind ?? BindNativeSession);
        if (native?.HasEventInterestPublisher == true)
            EventInterest = new GameEventInterest(Plugins, native, recordFailure);
        Notifications = new GameNotifications(Plugins, recordCost, recordFailure);
        OwnerWork = new OwnerWorkPump(Plugins, recordCost, recordFailure);
        Commands = new(Plugins);
    }

    private IPluginSession<Plugin> BindNativeSession(PluginGeneration generation, Type type) =>
        ManagedNotificationSession.Bind(generation, type, nativeServices, EventInterest);

    /// <summary>Bind the trusted provider's immutable table and opaque game token on its owner thread.</summary>
    /// <remarks>Reads end at RevokeNativeReads. An event-interest publisher lives until its event owner retires. Only this call needs the table bytes.</remarks>
    public static unsafe GameHost WithNativeReads(nint gameToken, void* table, nuint availableBytes,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure)
    {
        var native = new NativeGameServices(gameToken, table, availableBytes);
        return new GameHost(null, native, recordCost, recordFailure);
    }

    /// <summary>Stop plugin reads before the native owner releases its services. Notifications remain separate.</summary>
    public void RevokeNativeReads() => nativeServices?.Revoke();

    public PluginManager<Plugin> Plugins { get; }
    public GameNotifications Notifications { get; }
    internal GameEventInterest? EventInterest { get; }
    internal bool GeneratorCohortEnabled { get; }
    internal bool ConnectionOpeningEnabled { get; }
    internal bool BeforeCustomEffectEnabled { get; }
    internal bool BeforeDamageEnabled { get; }
    internal bool BeforeRoleChangeEnabled { get; }
    internal bool FacilityCohortEnabled { get; }
    internal bool RoundCohortEnabled { get; }
    internal bool ArrivalEnabled { get; }
    internal bool FacilityPropsPostEnabled { get; }
    internal bool Scp049ResurrectionPostEnabled { get; }
    internal bool Scp914ItemOutcomeEnabled { get; }
    internal bool Scp914PostEnabled { get; }
    internal bool VoiceObservationsEnabled { get; }
    internal bool FirearmFirePostEnabled { get; }
    internal bool ThrownGrenadePostEnabled { get; }
    internal bool CassieRadioPostEnabled { get; }
    internal bool StockItemPostEnabled { get; }
    internal bool LocalObservationsPostEnabled { get; }
    internal bool RoundObservationsEnabled { get; }
    internal bool PlayerTransitionsEnabled { get; }
    internal bool SessionObservationsEnabled { get; }
    internal bool PlayerLeavingEnabled { get; }
    internal bool ConnectionStatePostEnabled { get; }
    internal bool StockEffectStateEnabled { get; }
    internal bool HandcuffPostEnabled { get; }
    internal bool IntercomPostEnabled { get; }
    internal bool WarheadPostEnabled { get; }
    internal bool PlayerOutcomePostEnabled { get; }
    internal bool CustomEffectTickEnabled { get; }
    internal bool CustomEffectPostEnabled { get; }
    internal bool ItemUseCompletedEnabled { get; }
    internal bool InventoryStatePostEnabled { get; }
    internal bool ItemLifecyclePostEnabled { get; }
    internal bool PocketPostEnabled { get; }
    internal OwnerWorkPump OwnerWork { get; }
    internal GameCommandDispatcher Commands { get; }
}
