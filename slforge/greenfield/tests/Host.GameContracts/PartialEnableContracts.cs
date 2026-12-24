using System.Reflection;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.Host.Packages;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class Program
{
    private static void CheckPartialEnableRollback(string[] args)
    {
        if (args is not ["--partial-enable-rollback", string scope, string aimDll, string digest] ||
            !Path.IsPathFullyQualified(scope) || !Path.IsPathFullyQualified(aimDll) ||
            File.Exists(scope) || Directory.Exists(scope))
            throw new ArgumentException("Expected a fresh private scope, the AimCounter DLL and its SHA-256.");

        const string aim = "example.aim-counter";
        const string neighbor = "neighbor";
        string directory = Directory.CreateDirectory(Path.Combine(scope, "Plugins")).FullName;
        Directory.CreateDirectory(Path.Combine(scope, "Dependencies"));
        string staged = Path.Combine(directory, "AimCounterPlugin.dll");
        File.Copy(aimDll, staged, overwrite: false);
        PluginImageSource original = EmbeddedPackages.CaptureStandalone(scope, aim, digest, typeof(Plugin));

        var attempts = new List<string>();
        var diagnostics = new List<Exception>();
        PluginGeneration? failingOwner = null;
        var host = new GameHost((owner, type) =>
        {
            if (type.FullName == typeof(PartialEnableProbe).FullName) failingOwner = owner;
            return ManagedNotificationSession.Bind(owner, type);
        }, (owner, _, _) => attempts.Add(owner), (_, _, error) => diagnostics.Add(error));

        // Inspect the SDK's real channel without opening a new public test hook.
        var channels = typeof(Plugin).GetProperty("EventChannels", BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException("SDK event channels unavailable.");
        var ads = channels.PropertyType.GetProperty("FirearmAdsChangedChannel", BindingFlags.NonPublic | BindingFlags.Instance)
            ?? throw new InvalidOperationException("SDK ADS channel unavailable.");
        var subscribed = ads.PropertyType.GetProperty("HasSubscribers", BindingFlags.Public | BindingFlags.Instance)
            ?? throw new InvalidOperationException("SDK ADS interest unavailable.");
        bool HasAds(Plugin plugin) => subscribed.GetValue(ads.GetValue(channels.GetValue(plugin))) is bool value
            ? value
            : throw new InvalidOperationException("SDK ADS interest is not Boolean.");

        byte[] fixture = File.ReadAllBytes(typeof(PartialEnableProbe).Assembly.Location);
        PluginImageSource Source(Type type, Action<Type>? qualify = null) =>
            new(() => new ProbeContext(), context =>
            {
                using var input = new MemoryStream(fixture, writable: false);
                var actual = context.LoadFromStream(input).GetType(type.FullName!, throwOnError: true)!;
                qualify?.Invoke(actual);
                return actual;
            });

        Plugin? partial = null;
        PluginImageSource replacement = Source(typeof(PartialEnableProbe), type =>
        {
            Action<Plugin> afterSubscription = plugin =>
            {
                Require(partial is null && HasAds(plugin) && !plugin.LifetimeToken.IsCancellationRequested,
                    "No live registration before the replacement failure.");
                partial = plugin;
            };
            type.GetProperty(nameof(PartialEnableProbe.AfterSubscription))!.SetValue(null, afterSubscription);
        });

        host.Plugins.Load(aim, original);
        try
        {
            host.Plugins.Load(neighbor, Source(typeof(AdsProbe)));
            try
            {
                ActivePlugin<Plugin> previous = Find(aim);
                ActivePlugin<Plugin> peer = Find(neighbor);
                Fire(71);
                Require(AimStarts(previous.Instance) == 1 && Receipt(peer.Instance).EndsWith("/71/25/True", StringComparison.Ordinal),
                    "The original package and neighbor did not observe the setup event.");

                // A re-read from disk cannot accidentally pass as recovery of the original verified bytes.
                File.WriteAllBytes(staged, [0x00]);
                try { host.Plugins.Reload(aim, replacement); throw new Exception("Partial activation unexpectedly succeeded."); }
                catch (InvalidOperationException failure) when (
                    failure.Message == "Previous code reactivated as a fresh generation; internal state is not restored." &&
                    failure.InnerException is InvalidOperationException { Message: PartialEnableProbe.Failure }) { }

                ActivePlugin<Plugin> restored = Find(aim);
                ActivePlugin<Plugin> surviving = Find(neighbor);
                Require(failingOwner is not null && previous.Owner.Number < failingOwner.Number && failingOwner.Number < restored.Owner.Number &&
                        !ReferenceEquals(previous.Instance, restored.Instance) && restored.Instance.GetType().FullName == "Example.AimCounterPlugin" &&
                        restored.Instance.GetType().Assembly.ManifestModule.ModuleVersionId == previous.Instance.GetType().Assembly.ManifestModule.ModuleVersionId &&
                        AimStarts(restored.Instance) == 0 && HasAds(restored.Instance) && !restored.Instance.LifetimeToken.IsCancellationRequested,
                    "Recovery did not reactivate the captured code in a new generation with fresh state.");
                Require(partial is not null && partial.LifetimeToken.IsCancellationRequested && !HasAds(partial) &&
                        (bool)partial.GetType().GetProperty(nameof(PartialEnableProbe.DisabledWithCanceledLifetime))!.GetValue(partial)! &&
                        previous.Instance.LifetimeToken.IsCancellationRequested && !HasAds(previous.Instance),
                    "An old or partially enabled registration/lifetime survived retirement.");
                Require(ReferenceEquals(surviving.Owner, peer.Owner) && ReferenceEquals(surviving.Instance, peer.Instance) &&
                        !surviving.Instance.LifetimeToken.IsCancellationRequested && HasAds(surviving.Instance),
                    "An independent neighbor was replaced, canceled, or unsubscribed.");
                Fire(72);
                Require(AimStarts(restored.Instance) == 1 && AimStarts(previous.Instance) == 1 &&
                        Receipt(surviving.Instance).EndsWith("/72/25/True", StringComparison.Ordinal) &&
                        attempts.SequenceEqual(new[] { aim, neighbor, aim, neighbor }) && diagnostics.Count == 0,
                    "Delivery was lost, duplicated, misrouted, or reported a hidden callback exception.");
            }
            finally { UnloadIfActive(neighbor); }
        }
        finally { UnloadIfActive(aim); }
        using var empty = host.Plugins.EnterCallbacks();
        Require(empty.Count == 0, "A plugin generation remained in the published roster.");
        Console.WriteLine("PASS: real partial OnEnabled after subscription; old and failed lifetimes canceled and channels cleared; pinned previous code recovered fresh; neighbor unchanged");

        void UnloadIfActive(string id)
        {
            bool isActive = false;
            using (var view = host.Plugins.EnterCallbacks())
                for (int i = 0; i < view.Count; i++)
                    if (view[i].Owner.Id == id) { isActive = true; break; }
            if (isActive) host.Plugins.Unload(id);
        }

        ActivePlugin<Plugin> Find(string id)
        {
            using var active = host.Plugins.EnterCallbacks();
            for (int index = 0; index < active.Count; index++)
                if (active[index].Owner.Id == id) return active[index];
            throw new InvalidOperationException($"Missing active plugin '{id}'.");
        }

        void Fire(ushort serial) =>
            host.Notifications.FirearmAdsChanged(new PlayerIncarnationIdentity(17, 22, -3, 5), serial, 25, true);
        static int AimStarts(Plugin plugin) => (int)plugin.GetType().GetProperty("AimStarts")!.GetValue(plugin)!;
        static string Receipt(Plugin plugin) => (string)plugin.GetType().GetProperty(nameof(AdsProbe.Receipt))!.GetValue(plugin)!;
    }
}

public sealed class PartialEnableProbe : Plugin
{
    public const string Failure = "fixture.partial-enable.after-subscription";
    public static Action<Plugin>? AfterSubscription { private get; set; }
    public bool DisabledWithCanceledLifetime { get; private set; }

    public override void OnEnabled()
    {
        Events.Firearm.FirearmAdsChanged(static _ =>
            throw new InvalidOperationException("The failing generation received a published event."));
        Action<Plugin> observer = AfterSubscription ?? throw new InvalidOperationException("Missing partial activation observer.");
        AfterSubscription = null;
        observer(this);
        throw new InvalidOperationException(Failure);
    }

    public override void OnDisabled() => DisabledWithCanceledLifetime = LifetimeToken.IsCancellationRequested;
}
