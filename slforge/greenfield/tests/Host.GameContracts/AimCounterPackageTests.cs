using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Packages;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class Program
{
    private const string SampleId = "example.aim-counter";
    private const string NeighborId = "z-probe";

    private readonly record struct PluginObservation(long Generation, WeakReference Context, CancellationToken Lifetime,
        int? AimStarts, string? Receipt);

    private static void VerifyAimCounterPackage(string scope, string sha256)
    {
        var attempts = new List<string>();
        var failures = new List<Exception>();
        var host = new GameHost(ManagedNotificationSession.Bind,
            (id, _, _) => attempts.Add(id), (_, _, error) => failures.Add(error));
        const nint owner = 19;
        ManagedEventOwner.Attach(owner, host.Notifications);
        try
        {
            var package = EmbeddedPackages.CaptureStandalone(scope, SampleId, sha256, typeof(Plugin));
            VerifyAliasRejectedBeforeOpen(host, package);
            host.Plugins.Load(SampleId, package);
            host.Plugins.Load(NeighborId, CreateObserverSource());
            var old = Observe(host, SampleId);
            var neighbor = Observe(host, NeighborId);
            Require(old.AimStarts == 0 && !old.Lifetime.IsCancellationRequested, "sample was not freshly enabled");
            Send(30, true, SampleId, NeighborId);
            Send(31, false, SampleId, NeighborId);
            Send(32, true, SampleId, NeighborId);
            Require(Observe(host, SampleId).AimStarts == 2, "committed aim-on/off sample sequence");
            Require(Observe(host, NeighborId).Receipt == "17/22/-3/0102030405060708/32/25/True", "neighbor before reload");

            host.Plugins.Reload(SampleId, EmbeddedPackages.CaptureStandalone(scope, SampleId, sha256, typeof(Plugin)));
            var fresh = Observe(host, SampleId);
            Require(fresh.Generation > old.Generation && fresh.AimStarts == 0 && old.Lifetime.IsCancellationRequested &&
                !fresh.Lifetime.IsCancellationRequested, "new generation, zero state and old lifetime cancellation");
            RequireCollected(old.Context, "old sample context was retained after reload");
            var unchanged = Observe(host, NeighborId);
            Require(unchanged.Generation == neighbor.Generation && !neighbor.Lifetime.IsCancellationRequested &&
                SameContext(neighbor.Context, unchanged.Context), "neighbor generation or ALC replaced");
            Send(33, true, SampleId, NeighborId);
            Require(Observe(host, SampleId).AimStarts == 1, "new sample received a duplicate or missed notification");

            host.Plugins.Unload(SampleId);
            Require(fresh.Lifetime.IsCancellationRequested, "reloaded sample lifetime not cancelled");
            RequireCollected(fresh.Context, "reloaded sample ALC retained after unload");
            Send(34, true, NeighborId);
            Require(Observe(host, NeighborId).Receipt == "17/22/-3/0102030405060708/34/25/True", "neighbor after sample unload");
            host.Plugins.Unload(NeighborId);
            Require(neighbor.Lifetime.IsCancellationRequested, "neighbor did not retire on its own unload");
            RequireCollected(neighbor.Context, "neighbor ALC retained on its own unload");
            Require(failures.Count == 0, "unexpected managed subscriber failure");
            Console.WriteLine($"PASS: AimCounter embedded package; sha256={sha256}; generation={old.Generation}->{fresh.Generation}; neighbor={neighbor.Generation}; contexts-collected=3");
        }
        finally
        {
            try { UnloadIfActive(host, SampleId); }
            finally
            {
                try { UnloadIfActive(host, NeighborId); }
                finally { Require(ManagedEventOwner.Retire(owner) == GameOwnerStatus.Ok, "package event owner not retired"); }
            }
        }

        void Send(ushort serial, bool aimed, params string[] recipients)
        {
            attempts.Clear();
            var value = new FirearmAdsChanged { Incarnation = 0x0102030405060708, Connection = 17, Net = 22,
                Player = -3, ItemType = 25, Serial = serial, Aimed = aimed ? (byte)1 : (byte)0, Reserved = 0 };
            delegate* unmanaged[Cdecl]<nint, FirearmAdsChanged*, int> publish = &GameIngress.FirearmAdsChanged;
            Require(publish(owner, &value) == (int)NotificationStatus.Ok &&
                attempts.SequenceEqual(recipients), "wrong ADS delivery order or recipients");
        }
    }

    private static void VerifyAliasRejectedBeforeOpen(GameHost host, SLForge.Host.Loader.PluginImageSource package)
    {
        const string alias = "example.aliased";
        bool opened = false;
        var observed = package with { CreateContext = () => { opened = true; return package.CreateContext(); } };
        try
        {
            host.Plugins.Load(alias, observed);
            throw new InvalidOperationException("An alias was admitted instead of the embedded manifest ID.");
        }
        catch (InvalidDataException error) when (error.Message.Contains(SampleId, StringComparison.Ordinal) &&
            error.Message.Contains(alias, StringComparison.Ordinal))
        {
            using var active = host.Plugins.EnterCallbacks();
            Require(!opened && active.Count == 0, "alias created a plugin context or changed the active set");
        }
        finally
        {
            UnloadIfActive(host, alias);
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static PluginObservation Observe(GameHost host, string id)
    {
        using var active = host.Plugins.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
        {
            var entry = active[i];
            if (entry.Owner.Id != id) continue;
            var instance = entry.Instance;
            Type type = instance.GetType();
            var context = AssemblyLoadContext.GetLoadContext(type.Assembly);
            Require(context is { IsCollectible: true } && type.BaseType == typeof(Plugin) && instance.Id == id,
                "entry must bind the shared SDK identity inside its owned collectible context");
            if (id == SampleId)
            {
                Require(type.FullName == "Example.AimCounterPlugin" && type.Assembly.GetName().Name == "AimCounterPlugin",
                    "unexpected package entry type or assembly");
            }
            return new PluginObservation(entry.Owner.Number, new WeakReference(context), instance.LifetimeToken,
                (int?)type.GetProperty("AimStarts")?.GetValue(instance), (string?)type.GetProperty("Receipt")?.GetValue(instance));
        }
        throw new InvalidOperationException($"Missing active plugin {id}.");
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static bool SameContext(WeakReference first, WeakReference second) =>
        first.Target is { } target && ReferenceEquals(target, second.Target);

    private static void RequireCollected(WeakReference context, string failure)
    {
        for (int i = 0; i < 12 && context.IsAlive; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
        }
        Require(!context.IsAlive, failure);
    }

    private static void UnloadIfActive(GameHost host, string id)
    {
        bool found = false;
        using (var active = host.Plugins.EnterCallbacks())
        {
            for (int i = 0; i < active.Count; i++) found |= active[i].Owner.Id == id;
        }
        if (found) host.Plugins.Unload(id);
    }
}
