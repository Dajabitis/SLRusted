using System.Runtime.Loader;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Results;
using SLForge.SDK.Plugin;
using PluginGeneration = SLForge.NextGen.Runtime.Lifecycle.PluginGeneration;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Stage 4 multi-plugin dispatch coverage. These tests exercise the production
/// host/bridge path with several distinct NextGen owners and at least one real
/// legacy SDK probe. Native HP application and the native commit are outside
/// managed code: the pre tests prove that a proposal never synthesizes AfterDamage,
/// and the post test drives only the production dispatcher with a native-shaped
/// committed snapshot.
/// </summary>
public sealed class MultiPluginDispatchTests
{
    private const double SeedDamage = 10d;

    [Test("S4-02 MultiPluginBefore_CanonicalOrderAndVeto_ReachLegacyOnce_NoPostSynthesized")]
    public void MultiPluginBefore_OrderVetoAndLegacy()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        Assert.NotNull(host.NextGenBeforeDamage, "the pre-damage bridge was activated");
        Assert.NotNull(host.NextGenAfterDamage, "the post route is enabled separately for this test");
        host.Plugins.Load("legacy-veto-observer", E2EProbeSource(typeof(LegacyVetoObserverProbe)));
        ProposalOnlyBeforeDamageBridge bridge = host.NextGenBeforeDamage!;

        var alpha = new EventOwner("alpha", 1);
        var beta = new EventOwner("beta", 1);
        var gamma = new EventOwner("gamma", 1);
        var order = new List<string>();
        double alphaSeen = -1d;
        double betaSeen = -1d;
        double gammaSeen = -1d;
        bool gammaSawCancelled = false;
        string? gammaCancelReason = null;
        int postCalls = 0;

        // Registration order is deliberately not dispatch order: beta, alpha, gamma.
        bridge.Register(beta, args =>
        {
            order.Add("beta");
            betaSeen = args.Amount;
            args.Cancel("beta-veto");
        }, priority: 10, handlerName: "beta");
        bridge.Register(alpha, args =>
        {
            order.Add("alpha");
            alphaSeen = args.Amount;
            args.Amount = 8d;
        }, priority: 10, handlerName: "alpha");
        bridge.Register(gamma, args =>
        {
            order.Add("gamma");
            gammaSeen = args.Amount;
            gammaSawCancelled = args.IsCancelled;
            gammaCancelReason = args.CancelReason;
            args.Cancel("gamma-veto");
            args.Amount = 7d;
        }, priority: 0, handlerName: "gamma");
        bridge.Bus.SubscribeAfterDamage(alpha, _ => postCalls++, 0, "post-observer");

        var inventory = bridge.HandlerInventory;
        Assert.Equal(4, inventory.Count,
            "three NextGen rows plus the host's legacy-compat row are visible");
        Assert.Equal(1, inventory.Count(row => row.Kind == BeforeDamageHandlerKind.LegacyCompatibility),
            "the legacy compatibility row is preserved exactly once");
        Assert.True(inventory.Any(row => row.Kind == BeforeDamageHandlerKind.LegacyCompatibility
                && row.Priority == int.MaxValue),
            "the legacy row stays after every NextGen priority");
        Assert.True(bridge.HasLegacyCompatibility, "the production legacy compatibility row is present");

        BeforeDamageInput input = NewInput();
        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.SequenceEqual(new[] { "alpha", "beta", "gamma" }, order,
            "priority DESC then plugin id ordinal ASC puts alpha before beta at equal priority and gamma last; registration order is irrelevant");
        Assert.Equal(SeedDamage, alphaSeen, "alpha sees the native seed");
        Assert.Equal(8d, betaSeen, "alpha's accepted adjustment is visible to the next owner");
        Assert.Equal(8d, gammaSeen, "gamma sees only accepted earlier changes");
        Assert.True(gammaSawCancelled, "the beta veto is sticky for later owners");
        Assert.Equal("beta-veto", gammaCancelReason, "the first veto reason sticks; a later cancel cannot replace it");
        Assert.True(cancelled, "the accepted veto reaches the host proposal");
        Assert.Equal(5d, damage,
            "the real legacy probe ran after NextGen, saw the sticky cancellation and set 5");
        Assert.Equal(0, postCalls,
            "a NextGen pre proposal never synthesizes the post event; only the native commit boundary may do so");
    }

    [Test("S4-02 MultiPluginBefore_FaultingOwnerRollsBackOnlyItsChanges_OthersAndLegacyRun")]
    public void MultiPluginBefore_FaultIsolation()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        Assert.NotNull(host.NextGenBeforeDamage, "the pre-damage bridge was activated");
        host.Plugins.Load("legacy-probe", E2EProbeSource(typeof(LegacyDamageProbe)));
        ProposalOnlyBeforeDamageBridge bridge = host.NextGenBeforeDamage!;

        var alpha = new EventOwner("alpha", 1);
        var beta = new EventOwner("beta", 1);
        var gamma = new EventOwner("gamma", 1);
        var order = new List<string>();
        double betaSeen = -1d;
        double gammaSeen = -1d;
        bool gammaSawCancelled = true;

        bridge.Register(alpha, args =>
        {
            order.Add("alpha");
            args.Amount = 8d;
        }, priority: 10, handlerName: "alpha");
        bridge.Register(beta, args =>
        {
            order.Add("beta");
            betaSeen = args.Amount;
            args.Amount = 99d;
            args.Cancel("fault-veto");
            throw new InvalidOperationException("intentional fault isolation probe");
        }, priority: 5, handlerName: "failing-beta");
        bridge.Register(gamma, args =>
        {
            order.Add("gamma");
            gammaSeen = args.Amount;
            gammaSawCancelled = args.IsCancelled;
            args.Amount = 7d;
        }, priority: 0, handlerName: "gamma");

        BeforeDamageInput input = NewInput();
        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.SequenceEqual(new[] { "alpha", "beta", "gamma" }, order,
            "the faulty owner is isolated and the later owner still runs");
        Assert.Equal(8d, betaSeen, "beta saw alpha's accepted proposal before it faulted");
        Assert.Equal(8d, gammaSeen,
            "beta's amount 99 was rolled back to the last accepted value");
        Assert.False(gammaSawCancelled,
            "beta's cancellation was rolled back with its amount and never reached gamma");
        Assert.True(bridge.HasLegacyCompatibility,
            "the legacy compatibility row survives the NextGen handler fault");
        Assert.False(cancelled, "a rolled-back cancellation cannot invent a host veto");
        Assert.Equal(3d, damage,
            "the real legacy probe still ran on the surviving proposal and set 3");
    }

    [Test("S4-02 MultiPluginBefore_UnloadRemovesOnlyRetiredGeneration_NewGenerationAndLegacySurvive")]
    public void MultiPluginBefore_UnloadAndGenerationSafety()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        Assert.NotNull(host.NextGenBeforeDamage, "the pre-damage bridge was activated");
        host.Plugins.Load("legacy-probe", E2EProbeSource(typeof(LegacyDamageProbe)));
        ProposalOnlyBeforeDamageBridge bridge = host.NextGenBeforeDamage!;

        var alphaOld = new PluginGeneration(GenerationId.FromValue("alpha", 1));
        var alphaNew = new PluginGeneration(GenerationId.FromValue("alpha", 2));
        var beta = new EventOwner("beta", 1);
        Assert.True(alphaOld.Enable(), "the old alpha generation is enabled");
        Assert.True(alphaNew.Enable(), "the replacement alpha generation is enabled");
        var order = new List<string>();

        bridge.Register(alphaOld, args =>
        {
            order.Add("alpha#1");
            args.Amount = 100d;
        }, priority: 10, handlerName: "alpha-old");
        bridge.Register(alphaNew, args =>
        {
            order.Add("alpha#2");
            args.Amount += 1d;
        }, priority: 10, handlerName: "alpha-new");
        bridge.Register(beta, args =>
        {
            order.Add("beta");
            args.Amount += 2d;
        }, priority: 0, handlerName: "beta");

        alphaOld.Unload();
        Assert.False(alphaOld.IsActive, "the unloaded generation is no longer active");
        Assert.Throws<InvalidOperationException>(
            () => bridge.Register(alphaOld, _ => order.Add("late"), 0, "late-alpha"),
            "a retired generation cannot register a late handler");

        BeforeDamageInput input = NewInput();
        (double damage, bool cancelled) = host.Notifications.BeforeDamage(input, SeedDamage, false);

        Assert.SequenceEqual(new[] { "alpha#2", "beta" }, order,
            "unload removed only alpha#1; the new generation with the same plugin id still runs before beta");
        Assert.False(cancelled, "no veto was issued");
        Assert.Equal(3d, damage,
            "the legacy compatibility row still ran after the surviving NextGen owners");
    }

    [Test("S4-02 MultiPluginAfter_OrderAndFaultIsolation_UnloadRemovesOldGeneration")]
    public void MultiPluginAfter_OrderFaultAndUnload()
    {
        var bus = new EventBus();
        var dispatcher = new NextGenAfterDamageDispatcher(bus);
        var alphaOld = new PluginGeneration(GenerationId.FromValue("alpha", 1));
        var alphaNew = new PluginGeneration(GenerationId.FromValue("alpha", 2));
        Assert.True(alphaOld.Enable(), "the old post owner generation is enabled");
        Assert.True(alphaNew.Enable(), "the replacement post owner generation is enabled");
        var beta = new EventOwner("beta", 1);
        var order = new List<string>();

        bus.SubscribeAfterDamage(alphaOld, _ => order.Add("alpha#1"), 0, "alpha-old");
        bus.SubscribeAfterDamage(alphaNew, _ =>
        {
            order.Add("alpha#2");
            throw new InvalidOperationException("intentional post fault probe");
        }, 0, "alpha-new");
        bus.SubscribeAfterDamage(beta, _ => order.Add("beta"), 0, "beta");

        alphaOld.Unload();
        var committed = new AfterDamageArgs(
            "s4-multi-post-1", new EntityId(100), new EntityId(7), SeedDamage, SeedDamage,
            "bullet", 1, false);
        AfterDamageDispatchResult result = dispatcher.Dispatch(committed);

        Assert.True(result.Dispatched, "the native-shaped committed callback dispatches once");
        Assert.Equal(2, result.HandlerInvocations, "both live post owners were invoked");
        Assert.Equal(1, result.HandlerFaults, "the old generation was removed; only alpha#2 faulted");
        Assert.Equal(OperationStatus.Applied, result.Status,
            "a post-handler fault cannot change the already-committed native result");
        Assert.SequenceEqual(new[] { "alpha#2", "beta" }, order,
            "the retired generation is skipped, alpha#2 runs before beta, and a post fault does not stop beta");
        Assert.False(alphaOld.IsActive, "the retired generation stays inactive");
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
    private static PluginImageSource E2EProbeSource(Type type)
    {
        byte[] image = File.ReadAllBytes(type.Assembly.Location);
        string name = type.FullName!;
        return new PluginImageSource(
            () => new E2EProbeLoadContext(),
            context =>
            {
                using var stream = new MemoryStream(image, writable: false);
                return context.LoadFromStream(stream).GetType(name, throwOnError: true)!;
            });
    }

    private sealed class E2EProbeLoadContext : AssemblyLoadContext
    {
        public E2EProbeLoadContext() : base(isCollectible: true)
        {
        }
    }
}
