using System.Runtime.Loader;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.NextGen.Runtime.Results;
using SLForge.SDK.Plugin;

namespace SLForge.NextGen.Tests;

/// <summary>
/// S4-02 follow-up (audit F-7): every scenario loads two distinct real SDK
/// <see cref="Plugin"/> types through <see cref="GameHost"/> and each plugin
/// registers its NextGen handlers only through the host-published
/// <see cref="INextGenPluginRegistration"/> context service. No synthetic
/// <see cref="SLForge.NextGen.Runtime.Events.EventOwner"/> is created by the test,
/// and no test discovers the host, bridge, bus or owner map by reflection.
/// </summary>
/// <remarks>
/// Cross-plugin observations are carried by the shared dispatch proposal itself
/// (amount and sticky cancellation), never by static state in the test assembly:
/// each probe lives in its own collectible load context, so only a value that
/// crosses the production dispatch boundary can prove ordering or rollback.
/// </remarks>
public sealed class TwoRealPluginRegistrationTests
{
    private const double SeedDamage = 10d;

    [Test("S4-02 TwoRealPluginsBefore_EqualPriorityUsesPluginIdOrder")]
    public void TwoRealPluginsBefore_EqualPriorityUsesPluginIdOrder()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        Assert.True(host.NextGenBeforeDamageEnabled, "the host activated the NextGen pre route");

        // Load beta first so dispatch order cannot be mistaken for load order.
        host.Plugins.Load("s4-order-beta", ProbeSource(typeof(S4OrderBetaProbe)));
        host.Plugins.Load("s4-order-alpha", ProbeSource(typeof(S4OrderAlphaProbe)));

        BeforeDamageProposalResult result = host.NextGenBeforeDamage!.Propose(
            new EntityId(41), EntityId.None, SeedDamage, false, "tests");

        Assert.True(result.Succeeded, "both real plugin handlers produced a valid proposal");
        Assert.Equal(2, result.HandlerInvocations, "both real plugin owners were invoked");
        Assert.Equal(0, result.HandlerFaults, "neither real plugin owner faulted");
        // alpha (same priority, ordinal plugin id first) adds 2, then beta multiplies by 3.
        Assert.Equal(36d, result.Damage,
            "equal priority dispatches by plugin id ordinal, so alpha's add runs before beta's multiply");
        Assert.False(result.Cancelled, "neither real plugin vetoed");
        Assert.True(host.NextGenBeforeDamage.HandlerInventory.Any(row =>
                row.Kind == BeforeDamageHandlerKind.NextGen && row.OwnerPluginId == "s4-order-alpha") &&
            host.NextGenBeforeDamage.HandlerInventory.Any(row =>
                row.Kind == BeforeDamageHandlerKind.NextGen && row.OwnerPluginId == "s4-order-beta"),
            "the production inventory shows both real plugin owners");
    }

    [Test("S4-02 TwoRealPluginsBefore_VetoFromHigherPriorityOwnerReachesTheLowerOwner")]
    public void TwoRealPluginsBefore_VetoFromHigherPriorityOwnerReachesTheLowerOwner()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        host.Plugins.Load("s4-veto-beta", ProbeSource(typeof(S4VetoBetaProbe)));
        host.Plugins.Load("s4-veto-alpha", ProbeSource(typeof(S4VetoAlphaProbe)));

        BeforeDamageProposalResult result = host.NextGenBeforeDamage!.Propose(
            new EntityId(41), EntityId.None, SeedDamage, false, "tests");

        Assert.True(result.Succeeded, "the veto is a valid proposal");
        Assert.Equal(2, result.HandlerInvocations, "both real plugin owners ran");
        Assert.Equal(0, result.HandlerFaults, "a veto is not a handler fault");
        Assert.True(result.Cancelled, "the higher-priority real plugin's veto is the accepted cancellation");
        Assert.Equal(7d, result.Damage,
            "the lower-priority real plugin saw the accepted veto and wrote 7; an ordering or veto regression would yield 3");
    }

    [Test("S4-02 TwoRealPluginsBefore_FaultingOwnerRollsBackAndLaterOwnerSurvives")]
    public void TwoRealPluginsBefore_FaultingOwnerRollsBackAndLaterOwnerSurvives()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        host.Plugins.Load("s4-fault-alpha", ProbeSource(typeof(S4FaultAlphaProbe)));
        host.Plugins.Load("s4-fault-beta", ProbeSource(typeof(S4FaultBetaProbe)));

        BeforeDamageProposalResult result = host.NextGenBeforeDamage!.Propose(
            new EntityId(41), EntityId.None, SeedDamage, false, "tests");

        Assert.True(result.Succeeded, "one real plugin's exception does not fail the dispatch");
        Assert.Equal(2, result.HandlerInvocations, "the faulting owner and the surviving owner both ran");
        Assert.Equal(1, result.HandlerFaults, "the faulting real owner is isolated");
        Assert.False(result.Cancelled, "the faulting owner's veto was rolled back");
        Assert.Equal(11d, result.Damage,
            "the later real owner saw the rolled-back seed (10) rather than 99 and wrote 11; leaked state would yield 4");
        Assert.Equal(OperationStatus.Applied, result.Status, "the dispatch still returns an applied proposal");
    }

    [Test("S4-02 TwoRealPluginsBefore_UnloadAndReloadRemoveOnlyTheRetiredOwner")]
    public void TwoRealPluginsBefore_UnloadAndReloadRemoveOnlyTheRetiredOwner()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        host.Plugins.Load("s4-lifecycle-beta", ProbeSource(typeof(S4LifecycleBetaProbe)));
        host.Plugins.Load("s4-lifecycle-alpha", ProbeSource(typeof(S4LifecycleAlphaProbe)));

        long alphaGeneration = GenerationOf(host, "s4-lifecycle-alpha");
        long betaGeneration = GenerationOf(host, "s4-lifecycle-beta");
        Assert.Equal(11d, Propose(host).Damage, "alpha's double runs before beta's add: (5 * 2) + 1");
        Assert.Equal(3, host.NextGenBeforeDamage!.HandlerCount,
            "two real NextGen rows plus the host legacy-compat row");

        host.Plugins.Unload("s4-lifecycle-alpha");

        Assert.Equal(2, host.NextGenBeforeDamage.HandlerCount,
            "unload removes alpha's row and leaves beta's row plus legacy-compat");
        Assert.False(host.NextGenBeforeDamage.HandlerInventory.Any(row => row.OwnerPluginId == "s4-lifecycle-alpha"),
            "the retired real owner is gone from the production inventory");
        Assert.Equal(betaGeneration, GenerationOf(host, "s4-lifecycle-beta"),
            "unloading alpha does not replace or retire beta");
        Assert.Equal(6d, Propose(host).Damage,
            "the surviving real beta plugin still runs and writes 6; no retired alpha handler remains");
        Assert.True(host.NextGenBeforeDamage.HasLegacyCompatibility,
            "legacy compatibility survives a single real owner's unload");
        Assert.Equal(0, Propose(host).HandlerFaults, "neither remaining registration faults after the unload");

        host.Plugins.Load("s4-lifecycle-alpha", ProbeSource(typeof(S4LifecycleAlphaProbe)));
        long reloadedAlphaGeneration = GenerationOf(host, "s4-lifecycle-alpha");
        Assert.True(reloadedAlphaGeneration > alphaGeneration,
            "a reload of the same plugin id binds the loader's new real generation");
        Assert.Equal(betaGeneration, GenerationOf(host, "s4-lifecycle-beta"),
            "reloading alpha still does not touch the other real owner's generation");
        Assert.Equal(3, host.NextGenBeforeDamage.HandlerCount,
            "the reloaded alpha contributes exactly one fresh row, not a duplicate of the retired one");
        Assert.Equal(11d, Propose(host).Damage,
            "the reloaded alpha handler participates exactly once; a stale subscription would produce a different amount");
    }

    [Test("S4-02 TwoRealPluginsAfter_FaultIsolationAndUnloadReloadIsolation")]
    public void TwoRealPluginsAfter_FaultIsolationAndUnloadReloadIsolation()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        Assert.NotNull(host.NextGenAfterDamage, "the host activated the private post route for this scenario");
        host.Plugins.Load("s4-post-fault", ProbeSource(typeof(S4PostFaultProbe)));
        host.Plugins.Load("s4-post-survivor", ProbeSource(typeof(S4PostSurvivorProbe)));

        AfterDamageDispatchResult first = DispatchPost(host, "s4-post-1");
        Assert.True(first.Dispatched, "both real post owners received the native-shaped committed event");
        Assert.Equal(2, first.HandlerInvocations, "both real post owners were invoked");
        Assert.Equal(1, first.HandlerFaults, "one real post owner's exception is isolated");
        Assert.Equal(OperationStatus.Applied, first.Status, "a post fault cannot change the applied native result");

        host.Plugins.Unload("s4-post-fault");

        AfterDamageDispatchResult second = DispatchPost(host, "s4-post-2");
        Assert.Equal(1, second.HandlerInvocations, "the unloaded real post owner no longer runs");
        Assert.Equal(0, second.HandlerFaults, "the retired faulting post owner no longer faults");
        Assert.True(second.Dispatched, "the surviving real post owner still receives dispatch");

        host.Plugins.Load("s4-post-fault", ProbeSource(typeof(S4PostFaultProbe)));

        AfterDamageDispatchResult third = DispatchPost(host, "s4-post-3");
        Assert.Equal(2, third.HandlerInvocations,
            "the reloaded real post owner contributes one new handler; the other real owner is still present");
        Assert.Equal(1, third.HandlerFaults,
            "the reloaded faulting post owner is isolated again and no stale handler was duplicated");
    }

    private static BeforeDamageProposalResult Propose(GameHost host) =>
        host.NextGenBeforeDamage!.Propose(new EntityId(41), EntityId.None, 5d, false, "tests");

    private static AfterDamageDispatchResult DispatchPost(GameHost host, string damageId) =>
        host.NextGenAfterDamage!.Dispatch(
            new AfterDamageArgs(damageId, new EntityId(41), EntityId.None, 10d, 7d, "tests", 3, false));

    private static long GenerationOf(GameHost host, string pluginId) =>
        host.NextGenBeforeDamage!.HandlerInventory.Single(row => row.OwnerPluginId == pluginId).OwnerGeneration;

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

// ---- Pre-damage real plugin owners -------------------------------------------------

/// <summary>Equal-priority, lexicographically first owner: adds after the seed.</summary>
public sealed class S4OrderAlphaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args => args.Amount += 2d, priority: 7, handlerName: "s4-order-alpha");
    }
}

/// <summary>Equal-priority, lexicographically second owner: multiplies the earlier owner's result.</summary>
public sealed class S4OrderBetaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args => args.Amount *= 3d, priority: 7, handlerName: "s4-order-beta");
    }
}

/// <summary>Higher-priority owner that vetoes the proposal.</summary>
public sealed class S4VetoAlphaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args => args.Cancel("s4-veto-alpha"), priority: 20, handlerName: "s4-veto-alpha");
    }
}

/// <summary>Lower-priority owner that proves the earlier veto crossed the dispatch boundary.</summary>
public sealed class S4VetoBetaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args =>
        {
            args.Amount = args.IsCancelled ? 7d : 3d;
        }, priority: 5, handlerName: "s4-veto-beta");
    }
}

/// <summary>Higher-priority owner whose amount, veto and exception must all be rolled back.</summary>
public sealed class S4FaultAlphaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args =>
        {
            args.Amount = 99d;
            args.Cancel("s4-fault-veto");
            throw new InvalidOperationException("intentional real-owner fault probe");
        }, priority: 20, handlerName: "s4-fault-alpha");
    }
}

/// <summary>Lower-priority owner that reports what survived the other owner's fault.</summary>
public sealed class S4FaultBetaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args =>
        {
            args.Amount = args.IsCancelled ? 4d : args.Amount + 1d;
        }, priority: 5, handlerName: "s4-fault-beta");
    }
}

/// <summary>Lifecycle owner whose handler doubles the proposal.</summary>
public sealed class S4LifecycleAlphaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args => args.Amount *= 2d, priority: 20, handlerName: "s4-lifecycle-alpha");
    }
}

/// <summary>Lifecycle owner whose handler adds one after the alpha owner.</summary>
public sealed class S4LifecycleBetaProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args => args.Amount += 1d, priority: 5, handlerName: "s4-lifecycle-beta");
    }
}

// ---- Post-damage real plugin owners ------------------------------------------------

/// <summary>Post owner whose handler always faults; the fault must be isolated.</summary>
public sealed class S4PostFaultProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterAfterDamage(static _ => throw new InvalidOperationException("intentional real post-owner fault"), priority: 20, handlerName: "s4-post-fault");
    }
}

/// <summary>Post owner that must keep receiving committed events while the other faults or unloads.</summary>
public sealed class S4PostSurvivorProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterAfterDamage(static _ => { }, priority: 5, handlerName: "s4-post-survivor");
    }
}
