using System.Runtime.Loader;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Plugin;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Host-level tests for the supported NextGen plugin registration path. Every
/// registration in these tests is made by a loaded SDK plugin through the
/// host-published <see cref="INextGenPluginRegistration"/> service; no test
/// discovers the bridge, dispatcher, owner map or host through reflection.
/// </summary>
public sealed class NextGenPluginRegistrationTests
{
    [Test("NextGenRegistration_On_PluginRegistersThroughServices_AndUnloadRemovesTheRegistration")]
    public void On_PluginUsesSupportedService_AndUnloadRemovesRegistration()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        Assert.True(host.NextGenBeforeDamageEnabled, "the host activated NextGen for this scenario");

        host.Plugins.Load("supported-pre", ProbeSource(typeof(SupportedNextGenBeforeDamageProbe)));

        bool listed = host.NextGenBeforeDamage!.HandlerInventory.Any(entry =>
            entry.Kind == BeforeDamageHandlerKind.NextGen &&
            entry.Name == "supported-pre" &&
            entry.Source == "plugin" &&
            entry.OwnerPluginId == "supported-pre");
        Assert.True(listed, "the plugin's supported registration is visible in the production bridge inventory");
        Assert.Equal(2, host.NextGenBeforeDamage.HandlerCount,
            "inventory contains the plugin row and the host's legacy-compat row");
        long firstGeneration = host.NextGenBeforeDamage.HandlerInventory
            .Single(entry => entry.OwnerPluginId == "supported-pre").OwnerGeneration;

        BeforeDamageProposalResult registered = host.NextGenBeforeDamage.Propose(
            new EntityId(41), EntityId.None, 10d, false, "tests");
        Assert.True(registered.Succeeded, "the registered pre-damage handler produced a valid proposal");
        Assert.Equal(7d, registered.Damage,
            "the plugin's handler ran through the live bridge; the legacy-compat row is not a bus handler");

        host.Plugins.Unload("supported-pre");

        Assert.Equal(1, host.NextGenBeforeDamage.HandlerCount,
            "unload removes the plugin's handler from the bridge inventory");
        BeforeDamageProposalResult removed = host.NextGenBeforeDamage.Propose(
            new EntityId(41), EntityId.None, 10d, false, "tests");
        Assert.Equal(10d, removed.Damage,
            "the removed plugin handler no longer runs; the seed passes through unchanged");

        // Reloading the same plugin id must bind the fresh generation, not revive the retired one.
        host.Plugins.Load("supported-pre", ProbeSource(typeof(SupportedNextGenBeforeDamageProbe)));
        Assert.Equal(2, host.NextGenBeforeDamage.HandlerCount,
            "the reloaded plugin contributes exactly one new handler row");
        long reloadedGeneration = host.NextGenBeforeDamage.HandlerInventory
            .Single(entry => entry.OwnerPluginId == "supported-pre").OwnerGeneration;
        Assert.True(reloadedGeneration > firstGeneration,
            "the supported service owns handlers under the loader's new plugin generation");
        BeforeDamageProposalResult reloaded = host.NextGenBeforeDamage.Propose(
            new EntityId(41), EntityId.None, 10d, false, "tests");
        Assert.Equal(7d, reloaded.Damage, "the reloaded plugin's handler is live on the bridge");
    }

    [Test("NextGenRegistration_On_PluginRegistersPostThroughServices_AndUnloadRemovesTheHandler")]
    public void On_PluginUsesAfterDamageService_AndUnloadRemovesPostHandler()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        Assert.NotNull(host.NextGenAfterDamage, "the post route is active for this scenario");

        host.Plugins.Load("supported-post", ProbeSource(typeof(SupportedNextGenAfterDamageProbe)));

        AfterDamageDispatchResult first = host.NextGenAfterDamage!.Dispatch(
            new AfterDamageArgs("supported-post-1", new EntityId(41), EntityId.None, 10d, 7d, "tests", 3, false));
        Assert.True(first.Dispatched, "the native post dispatch reached the post channel");
        Assert.Equal(1, first.HandlerInvocations,
            "the plugin's supported post registration reached dispatch");
        Assert.Equal(1, first.HandlerFaults,
            "the probe deliberately faults; its invocation is observable through handler isolation");

        host.Plugins.Unload("supported-post");

        AfterDamageDispatchResult second = host.NextGenAfterDamage.Dispatch(
            new AfterDamageArgs("supported-post-2", new EntityId(41), EntityId.None, 10d, 7d, "tests", 3, false));
        Assert.Equal(0, second.HandlerInvocations,
            "unload removes the plugin's post handler from the live bus");
        Assert.Equal(0, second.HandlerFaults,
            "the retired probe handler cannot fault after unload");
    }

    [Test("NextGenRegistration_Off_ServiceIsAbsent_AndPluginRegistrationFailsClosed")]
    public void Off_ServiceAbsent_PluginRegistrationFailsClosed()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.None);
        Assert.Null(host.NextGenBeforeDamage, "no NextGen bridge exists while OFF");
        Assert.Null(host.NextGenAfterDamage, "no NextGen post dispatcher exists while OFF");

        Assert.Throws<KeyNotFoundException>(
            () => host.Plugins.Load("supported-unavailable", ProbeSource(typeof(SupportedNextGenUnavailableProbe))),
            "the NextGen registration service is not published while OFF; a plugin cannot silently register");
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

/// <summary>Registers a pre-damage handler only through the supported context service.</summary>
public sealed class SupportedNextGenBeforeDamageProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterBeforeDamage(static args => args.Amount = 7d, 10, "supported-pre");
    }
}

/// <summary>Registers a post-damage handler only through the supported context service.</summary>
public sealed class SupportedNextGenAfterDamageProbe : Plugin
{
    public override void OnEnabled()
    {
        INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
        _ = nextGen.RegisterAfterDamage(static _ => throw new InvalidOperationException("supported post probe fault"), 10, "supported-post");
    }
}

/// <summary>Requires the service so the OFF host must fail closed instead of allowing registration.</summary>
public sealed class SupportedNextGenUnavailableProbe : Plugin
{
    public override void OnEnabled() => _ = Context.Services.Get<INextGenPluginRegistration>();
}
