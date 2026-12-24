using System.Runtime.Loader;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Integration tests for the real Greenfield pre-damage ingress with the NextGen
/// opt-in ON and OFF. The host is constructed exactly like production (public ctor,
/// environment flag read at construction); the native inline hook is not involved.
/// </summary>
/// <remarks>
/// The legacy probe is a real SDK <see cref="Plugin"/> loaded into the host's plugin
/// manager. Under ON the host runs one managed pre-damage path: NextGen handlers
/// first, then the authentic legacy SDK damage loop (the production
/// <c>legacy-compat</c> row) exactly once with the resulting amount and sticky
/// cancellation. A probe that changes the proposal to 3 therefore proves the legacy
/// path ran; NextGen handlers still run first and see the incoming proposal. The
/// native post-commit route is separate and opt-in; these tests scrub its
/// environment variable so an ambient value cannot enable it and dispatch
/// <c>AfterDamage</c> during a pre-damage call. Native HP application is outside
/// managed code: these tests prove the host returns one proposal and never
/// synthesizes <c>AfterDamage</c>, not that a native hit lands.
/// </remarks>
public sealed class HostBridgeTests
{
    private const string Flag = ProposalOnlyBeforeDamageBridge.EnvironmentFlag;
    private const string NativeAfterDamageFlag = "SLFORGE_PRIVATE_AFTER_DAMAGE";
    private const double LegacyDamage = 3d;
    private const double LegacyVetoObservedDamage = 5d;
    private const double LegacyUnvetoedDamage = 7d;
    private const double SeedDamage = 10d;

    [Test("HostBridge_Off_LegacyDamageSubscriberStillRuns_AndNoNextGenBridgeExists")]
    public void Off_LegacySubscriberStillRuns()
    {
        using var environment = UseEnvironment(optIn: false);
        GameHost host = NewHost(out _);
        Assert.False(host.NextGenBeforeDamageEnabled, "the opt-in flag defaults to OFF");
        Assert.Null(host.NextGenBeforeDamage, "no NextGen bridge object exists while OFF");

        host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));
        BeforeDamageInput input = NewInput();
        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.Equal(LegacyDamage, damage, "the legacy SDK damage subscriber still runs unchanged when OFF");
        Assert.False(cancelled, "the legacy subscriber did not veto");
    }

    [Test("HostBridge_On_NextGenHandlerAndLegacySubscriberBothRunOnce_NoAfterDamage")]
    public void On_NextGenAndLegacyBothRunOnce()
    {
        using var environment = UseEnvironment(optIn: true);
        GameHost host = NewHost(out _);
        Assert.True(host.NextGenBeforeDamageEnabled, "the flag is captured at host construction");
        Assert.NotNull(host.NextGenBeforeDamage, "the ON host exposes the NextGen bridge");
        Assert.True(host.NextGenBeforeDamage!.HasLegacyCompatibility,
            "the host registered the production legacy-compat row at startup");
        host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));

        var owner = new EventOwner("nextgen-probe", 1);
        int handlerCalls = 0;
        int afterCalls = 0;
        double seedSeenByHandler = -1d;
        host.NextGenBeforeDamage.Register(
            owner,
            args =>
            {
                handlerCalls++;
                seedSeenByHandler = args.Amount;
                args.Amount = 7d;
            },
            0,
            "adjust");

        Assert.Equal(2, host.NextGenBeforeDamage.HandlerCount,
            "inventory lists the NextGen handler and the legacy-compat row");
        Assert.True(host.NextGenBeforeDamage.HandlerInventory.Any(entry =>
                entry.Kind == BeforeDamageHandlerKind.LegacyCompatibility && entry.Name == "legacy-compat"),
            "the legacy-compat row is visible in the startup inventory");
        host.NextGenBeforeDamage.Bus.SubscribeAfterDamage(owner, _ => afterCalls++, 0, "observe");

        BeforeDamageInput input = NewInput();
        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.Equal(SeedDamage, seedSeenByHandler, "the NextGen handler runs first and sees the native seed");
        Assert.Equal(1, handlerCalls, "the NextGen pre-damage handler runs exactly once");
        Assert.Equal(LegacyDamage, damage,
            "the legacy loop runs after NextGen and its 3-damage change is the returned proposal");
        Assert.False(cancelled, "neither side vetoed");
        Assert.Equal(0, afterCalls, "the proposal-only bridge never dispatches or synthesizes AfterDamage");
    }

    [Test("HostBridge_On_HandlerVeto_StaysSticky_AndLegacyStillObservesTheEvent")]
    public void On_VetoStaysStickyAndLegacyObserves()
    {
        using var environment = UseEnvironment(optIn: true);
        GameHost host = NewHost(out _);
        host.Plugins.Load("legacy-veto-observer", ProbeSource(typeof(LegacyVetoObserverProbe)));
        var owner = new EventOwner("nextgen-probe", 1);
        host.NextGenBeforeDamage!.Register(owner, args => args.Cancel("nextgen-veto"), 0, "veto");

        BeforeDamageInput input = NewInput();
        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.True(cancelled, "the NextGen veto reaches the native proposal");
        Assert.Equal(LegacyVetoObservedDamage, damage,
            "the legacy observer ran, saw the sticky veto (5) rather than an unvetoed event (7), and the veto is not dropped");
    }

    [Test("HostBridge_On_InvalidNextGenAmount_FallsBackToSeed_StillRunsLegacy_AndIsRecorded")]
    public void On_InvalidAmountFallsBackToSeedAndRunsLegacy()
    {
        using var environment = UseEnvironment(optIn: true);
        GameHost host = NewHost(out List<(string Id, string Operation, Exception Error)> failures);
        host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));
        host.NextGenBeforeDamage!.Register(
            new EventOwner("nextgen-probe", 1), args => args.Amount = double.NaN, 0, "poison");
        BeforeDamageInput input = NewInput();

        // The bridge reports the invalid proposal as a typed failure. The host
        // discards it (the seed is used unchanged) and still runs the legacy loop,
        // so a failed NextGen proposal can never silently drop legacy subscribers.
        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.Equal(LegacyDamage, damage,
            "the invalid NextGen amount is discarded and the legacy subscriber still runs");
        Assert.False(cancelled, "a failed proposal cannot invent a veto");
        Assert.True(failures.Exists(f => f.Id == "nextgen-before-damage" && f.Operation == "before_damage"),
            "the failed proposal is reported through the host failure callback; no exception escapes the ingress");
        Assert.True(failures.Exists(f => f.Error.Message.Contains("NaN", StringComparison.Ordinal)
                || f.Error.Message.Contains("ValidationFailed", StringComparison.Ordinal)
                || f.Error.Message.Contains("not a finite", StringComparison.Ordinal)),
            "the recorded failure explains that the NextGen amount was not a valid proposal");
    }

    [Test("HostBridge_On_ZeroNextGenHandlers_StillReachesLegacy_AndSeedCancellationStaysSticky")]
    public void On_ZeroHandlersStillReachesLegacy()
    {
        using var environment = UseEnvironment(optIn: true);
        GameHost host = NewHost(out _);
        Assert.True(host.NextGenBeforeDamageEnabled, "the flag is ON");
        host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));
        BeforeDamageInput input = NewInput();

        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);
        Assert.Equal(LegacyDamage, damage,
            "with no NextGen handler the seed reaches the legacy loop, whose subscriber sets 3; legacy is not bypassed");
        Assert.False(cancelled, "the native non-cancelled state reaches legacy and no veto is invented");

        (double vetoedDamage, bool vetoed) = host.Notifications.BeforeDamage(input, SeedDamage, true);
        Assert.Equal(LegacyDamage, vetoedDamage, "the legacy loop still runs when the native seed is already cancelled");
        Assert.True(vetoed, "the native seed cancellation is preserved and stays sticky");

        bool handlerSawCancelled = false;
        host.NextGenBeforeDamage!.Register(
            new EventOwner("nextgen-probe", 1), args => handlerSawCancelled = args.IsCancelled, 0, "observer");
        (double observedDamage, bool observedCancelled) = host.Notifications.BeforeDamage(input, SeedDamage, true);

        Assert.True(handlerSawCancelled, "a NextGen handler sees that the native seed was already cancelled");
        Assert.True(observedCancelled, "the seed cancellation stays sticky after the handler");
        Assert.Equal(LegacyDamage, observedDamage,
            "after the passive NextGen observer the legacy loop still runs and returns its proposal");
    }

    [Test("HostBridge_IdentityMapping_UsesDurableFields_IncarnationSeparates_AndAbsentAttackerIsNone")]
    public void IdentityMappingUsesDurableFields()
    {
        long durableA = HostCombatantIdentity.FromHost(5, 42, 7, 100UL).Value;
        long durableAgain = HostCombatantIdentity.FromHost(5, 42, 7, 100UL).Value;
        long otherIncarnation = HostCombatantIdentity.FromHost(5, 42, 7, 101UL).Value;
        long fallback = HostCombatantIdentity.FromHost(5, 0, 0, 0).Value;
        long durableButPlayerOnly = HostCombatantIdentity.FromHost(5, 1, 0, 0).Value;

        Assert.Equal(durableA, durableAgain, "the same durable tuple maps to the same opaque identity");
        Assert.NotEqual(durableA, otherIncarnation, "a different incarnation is a different identity; incarnation is not dropped");
        Assert.NotEqual(fallback, durableButPlayerOnly, "the connection-fallback domain never collides with the durable domain");

        using var environment = UseEnvironment(optIn: true);
        GameHost host = NewHost(out _);
        EntityId? seenVictim = null;
        EntityId? seenAttacker = null;
        host.NextGenBeforeDamage!.Register(new EventOwner("nextgen-probe", 1), args =>
        {
            seenVictim = args.Victim;
            seenAttacker = args.Attacker;
        }, 0, "identity");

        BeforeDamageInput input = NewInput();
        input.VictimIncarnation = 100UL;
        input.VictimPlayerId = 42;
        input.VictimNetId = 7;
        input.HasAttacker = 0;
        host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.True(seenVictim.HasValue, "the handler observed the victim identity");
        Assert.True(seenAttacker.HasValue, "the handler observed the attacker identity");
        Assert.Equal(durableA, seenVictim!.Value.Value,
            "the ingress maps durable victim fields, not the ephemeral connection id");
        Assert.Equal(EntityId.None.Value, seenAttacker!.Value.Value,
            "an absent attacker maps to the empty identity");
    }

    private static GameHost NewHost(out List<(string Id, string Operation, Exception Error)> failures)
    {
        var recorded = new List<(string Id, string Operation, Exception Error)>();
        GameHost host = new GameHost(
            ManagedNotificationSession.Bind,
            (_, _, _) => { },
            (id, operation, error) => recorded.Add((id, operation, error)));
        failures = recorded;
        return host;
    }

    private static BeforeDamageInput NewInput() => new()
    {
        Victim = 42,
        VictimNetId = 7,
        VictimPlayerId = 11,
        HasAttacker = 1,
        Attacker = 43,
        AttackerNetId = 8,
        AttackerPlayerId = 12,
        KindTag = 1,
        Translation = 0,
        VictimRole = 1,
    };

    /// <summary>
    /// Sets the opt-in flag for one test and clears the native post-commit flag, so
    /// an ambient environment cannot change what the host constructs. Restores both
    /// values afterwards.
    /// </summary>
    private static EnvironmentScope UseEnvironment(bool optIn)
    {
        return new EnvironmentScope(optIn ? "1" : null, null);
    }

    private sealed class EnvironmentScope : IDisposable
    {
        private readonly string? _previousFlag;
        private readonly string? _previousNativeAfterDamage;

        public EnvironmentScope(string? flag, string? nativeAfterDamage)
        {
            _previousFlag = Environment.GetEnvironmentVariable(Flag);
            _previousNativeAfterDamage = Environment.GetEnvironmentVariable(NativeAfterDamageFlag);
            Environment.SetEnvironmentVariable(Flag, flag);
            Environment.SetEnvironmentVariable(NativeAfterDamageFlag, nativeAfterDamage);
        }

        public void Dispose()
        {
            Environment.SetEnvironmentVariable(Flag, _previousFlag);
            Environment.SetEnvironmentVariable(NativeAfterDamageFlag, _previousNativeAfterDamage);
        }
    }

    /// <summary>Loads the probe from this test assembly into a collectible context, like a package image.</summary>
    private static PluginImageSource ProbeSource(Type type)
    {
        byte[] image = File.ReadAllBytes(type.Assembly.Location);
        string name = type.FullName!;
        return new PluginImageSource(
            () => new ProbeLoadContext(),
            context =>
            {
                using var stream = new MemoryStream(image, writable: false);
                return context.LoadFromStream(stream).GetType(name, throwOnError: true)!;
            });
    }

    private sealed class ProbeLoadContext : AssemblyLoadContext
    {
        public ProbeLoadContext() : base(isCollectible: true)
        {
        }
    }
}

/// <summary>A real legacy SDK damage subscriber; 3 is deliberately different from every NextGen value.</summary>
public sealed class LegacyDamageProbe : Plugin
{
    public override void OnEnabled() => Events.Player.Hurting(static args => args.Damage = 3d);
}

/// <summary>
/// A legacy subscriber that reports whether it observed the sticky cancellation: it
/// sets 5 on a vetoed event and 7 on an unvetoed one, so the final proposal tells
/// whether the legacy loop ran and which cancellation state it saw.
/// </summary>
public sealed class LegacyVetoObserverProbe : Plugin
{
    public override void OnEnabled() => Events.Player.Hurting(static args =>
        args.Damage = args.IsCancelled ? 5d : 7d);
}
