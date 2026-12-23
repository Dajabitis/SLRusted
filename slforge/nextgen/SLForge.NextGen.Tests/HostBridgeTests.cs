using System.Runtime.Loader;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Loader;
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
/// manager. Its SDK damage subscriber changes the proposal to 3, so observing 3 means
/// the legacy path ran, while observing the NextGen-adjusted value means it was
/// skipped. Native HP application is outside managed code: these tests prove the
/// host returns the proposal once and never dispatches <c>AfterDamage</c>, not that a
/// native hit lands.
/// </remarks>
public sealed class HostBridgeTests
{
    private const string Flag = ProposalOnlyBeforeDamageBridge.EnvironmentFlag;
    private const double LegacyDamage = 3d;
    private const double SeedDamage = 10d;

    [Test("HostBridge_Off_LegacyDamageSubscriberStillRuns_AndNoNextGenBridgeExists")]
    public void Off_LegacySubscriberStillRuns()
    {
        string? previous = Environment.GetEnvironmentVariable(Flag);
        Environment.SetEnvironmentVariable(Flag, null);
        try
        {
            GameHost host = NewHost(out _);
            Assert.False(host.NextGenBeforeDamageEnabled, "the opt-in flag defaults to OFF");
            Assert.Null(host.NextGenBeforeDamage, "no NextGen bridge object exists while OFF");

            host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));
            BeforeDamageInput input = NewInput();
            (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

            Assert.Equal(LegacyDamage, damage, "the legacy SDK damage subscriber still runs unchanged when OFF");
            Assert.False(cancelled, "the legacy subscriber did not veto");
        }
        finally
        {
            Environment.SetEnvironmentVariable(Flag, previous);
        }
    }

    [Test("HostBridge_On_NextGenHandlerRunsOnce_LegacySubscriberSkipped_NoAfterDamage")]
    public void On_NextGenRunsAndLegacySkipped()
    {
        string? previous = Environment.GetEnvironmentVariable(Flag);
        Environment.SetEnvironmentVariable(Flag, "1");
        try
        {
            GameHost host = NewHost(out _);
            Assert.True(host.NextGenBeforeDamageEnabled, "the flag is captured at host construction");
            Assert.NotNull(host.NextGenBeforeDamage, "the ON host exposes the NextGen bridge");
            host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));

            var owner = new EventOwner("nextgen-probe", 1);
            int handlerCalls = 0;
            int afterCalls = 0;
            host.NextGenBeforeDamage!.Bus.SubscribeBeforeDamage(
                owner, (_, args) => { handlerCalls++; args.Amount = 7d; }, 0, "adjust");
            host.NextGenBeforeDamage.Bus.SubscribeAfterDamage(owner, (_, _) => afterCalls++, 0, "observe");

            BeforeDamageInput input = NewInput();
            (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

            Assert.Equal(7d, damage, "the NextGen handler's proposal is returned; 3 would mean the legacy path also ran");
            Assert.False(cancelled, "the NextGen handler did not veto");
            Assert.Equal(1, handlerCalls, "the NextGen pre-damage handler runs exactly once");
            Assert.Equal(0, afterCalls, "the proposal-only bridge never dispatches AfterDamage");
        }
        finally
        {
            Environment.SetEnvironmentVariable(Flag, previous);
        }
    }

    [Test("HostBridge_On_HandlerVeto_ReturnsCancelled_AndLegacySubscriberStaysSkipped")]
    public void On_VetoReturnsCancelled()
    {
        string? previous = Environment.GetEnvironmentVariable(Flag);
        Environment.SetEnvironmentVariable(Flag, "1");
        try
        {
            GameHost host = NewHost(out _);
            host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));
            var owner = new EventOwner("nextgen-probe", 1);
            host.NextGenBeforeDamage!.Bus.SubscribeBeforeDamage(
                owner, (_, args) => args.Cancel("nextgen-veto"), 0, "veto");

            BeforeDamageInput input = NewInput();
            (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);
            Assert.Equal(SeedDamage, damage, "a veto leaves the proposed amount alone");
            Assert.True(cancelled, "the NextGen veto reaches the native proposal");
        }
        finally
        {
            Environment.SetEnvironmentVariable(Flag, previous);
        }
    }

    [Test("HostBridge_On_InvalidHandlerAmount_FailsIngress_SeedUnchanged_AndIsRecorded")]
    public void On_InvalidAmountFailsIngress()
    {
        string? previous = Environment.GetEnvironmentVariable(Flag);
        Environment.SetEnvironmentVariable(Flag, "1");
        try
        {
            GameHost host = NewHost(out List<(string Id, string Operation, Exception Error)> failures);
            host.NextGenBeforeDamage!.Bus.SubscribeBeforeDamage(
                new EventOwner("nextgen-probe", 1), (_, args) => args.Amount = double.NaN, 0, "poison");
            BeforeDamageInput input = NewInput();

            Exception? raised = null;
            try
            {
                host.Notifications.BeforeDamage(input, SeedDamage, false);
            }
            catch (InvalidOperationException error)
            {
                raised = error;
            }

            Assert.NotNull(raised, "a failed proposal must not look like an accepted NextGen decision");
            Assert.Contains("ValidationFailed", raised!.Message, "the failure carries the bridge's typed status");
            Assert.True(failures.Exists(f => f.Operation == "nextgen-before-damage"),
                "the failed proposal is reported through the host failure callback");
        }
        finally
        {
            Environment.SetEnvironmentVariable(Flag, previous);
        }
    }

    [Test("HostBridge_On_ZeroNextGenHandlers_PreservesSeedAndCancellation_WhileLegacySubscriberIsSkipped")]
    public void On_ZeroHandlersPreservesSeed()
    {
        string? previous = Environment.GetEnvironmentVariable(Flag);
        Environment.SetEnvironmentVariable(Flag, "1");
        try
        {
            GameHost host = NewHost(out _);
            Assert.True(host.NextGenBeforeDamageEnabled, "the flag is ON");
            host.Plugins.Load("legacy-probe", ProbeSource(typeof(LegacyDamageProbe)));
            BeforeDamageInput input = NewInput();

            (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);
            Assert.Equal(SeedDamage, damage, "with no NextGen handler the native seed passes through exactly once");
            Assert.False(cancelled, "the seed's non-cancelled state is unchanged; the legacy 3-damage subscriber did not run");

            (double vetoedDamage, bool vetoed) = host.Notifications.BeforeDamage(input, SeedDamage, true);
            Assert.Equal(SeedDamage, vetoedDamage, "the native amount is unchanged when the seed is already cancelled");
            Assert.True(vetoed, "the native seed cancellation is preserved");

            bool handlerSawCancelled = false;
            host.NextGenBeforeDamage!.Bus.SubscribeBeforeDamage(
                new EventOwner("nextgen-probe", 1), (_, args) => handlerSawCancelled = args.IsCancelled, 0, "observer");
            (double observedDamage, bool observedCancelled) = host.Notifications.BeforeDamage(input, SeedDamage, true);

            Assert.True(handlerSawCancelled, "a NextGen handler sees that the native seed was already cancelled");
            Assert.True(observedCancelled, "the seed cancellation stays sticky after the handler");
            Assert.Equal(SeedDamage, observedDamage, "a passive handler keeps the native amount");
        }
        finally
        {
            Environment.SetEnvironmentVariable(Flag, previous);
        }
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

        string? previous = Environment.GetEnvironmentVariable(Flag);
        Environment.SetEnvironmentVariable(Flag, "1");
        try
        {
            GameHost host = NewHost(out _);
            EntityId? seenVictim = null;
            EntityId? seenAttacker = null;
            host.NextGenBeforeDamage!.Bus.SubscribeBeforeDamage(new EventOwner("nextgen-probe", 1), (_, args) =>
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

            Assert.NotNull(seenVictim, "the handler observed the victim identity");
            Assert.NotNull(seenAttacker, "the handler observed the attacker identity");
            Assert.Equal(durableA, seenVictim!.Value.Value,
                "the ingress maps durable victim fields, not the ephemeral connection id");
            Assert.Equal(EntityId.None.Value, seenAttacker!.Value.Value,
                "an absent attacker maps to the empty identity");
        }
        finally
        {
            Environment.SetEnvironmentVariable(Flag, previous);
        }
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
