using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;
using AdsInput = SLForge.Greenfield.Wire.FirearmAdsChanged;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class Program
{
    private static void Main(string[] args)
    {
        if (args is ["--scoped-native-read-semantics"])
        {
            VerifyScopedNativeReadSemantics();
            return;
        }
        if (args.Length != 0)
        {
            if (args.Length != 3 || args[0] != "--aim-counter-reload" || !Path.IsPathFullyQualified(args[1]))
                throw new ArgumentException("Expected --aim-counter-reload <absolute package scope> <SHA-256>.");
            VerifyAimCounterPackage(args[1], args[2]);
            return;
        }

        var failures = new List<Exception>();
        var attempts = new List<string>();
        var host = new GameHost((_, type) => new OwnedProbe(type), (id, _, _) => attempts.Add(id), (_, _, error) => failures.Add(error));
        var source = CreateObserverSource();
        host.Plugins.Load("z-probe", source);
        host.Plugins.Load("a-probe", source);
        var handle = GCHandle.Alloc(host.Notifications);
        try { VerifyAds(host, GCHandle.ToIntPtr(handle), attempts, failures); }
        finally
        {
            handle.Free();
            host.Plugins.Unload("a-probe");
            host.Plugins.Unload("z-probe");
        }
    }

    private static PluginImageSource CreateObserverSource() => CreateProbeSource(typeof(AdsProbe));

    internal static PluginImageSource CreateProbeSource(Type type)
    {
        byte[] image = File.ReadAllBytes(type.Assembly.Location);
        string name = type.FullName!;
        return new PluginImageSource(
            () => new ProbeContext(),
            context =>
            {
                using var stream = new MemoryStream(image, writable: false);
                return context.LoadFromStream(stream).GetType(name, throwOnError: true)!;
            });
    }

    private static void VerifyAds(GameHost host, nint context, List<string> attempts, List<Exception> failures)
    {
        delegate* unmanaged[Cdecl]<nint, AdsInput*, int> notify = &GameIngress.FirearmAdsChanged;
        var valid = new AdsInput { Incarnation = 0x0102030405060708, Connection = 17, Net = 22,
            Player = -3, ItemType = 25, Serial = 3501, Aimed = 1, Reserved = 0 };

        Require(notify(context, null) == (int)NotificationStatus.InvalidInput, "null payload");
        Require(notify(0, &valid) == (int)NotificationStatus.HostError, "missing owner");
        AdsInput invalid = valid;
        invalid.Connection = -1; Reject(invalid);
        invalid = valid; invalid.Net = 0; Reject(invalid);
        invalid = valid; invalid.Incarnation = 0; Reject(invalid);
        invalid = valid; invalid.Aimed = 2; Reject(invalid);
        invalid = valid; invalid.Reserved = 1; Reject(invalid);

        var validPlayer = new PlayerIncarnationIdentity(17, 22, -3, valid.Incarnation);
        try
        {
            host.Notifications.FirearmAdsChanged(validPlayer with { ConnectionId = -1 }, 3501, 25, true);
            throw new Exception("A forged managed connection must be rejected.");
        }
        catch (ArgumentException) { }
        Require(attempts.Count == 0 && failures.Count == 0, "Invalid inputs entered plugin code.");

        Require(notify(context, &valid) == (int)NotificationStatus.Ok, "valid ADS with negative signed player ID");
        Require(attempts.SequenceEqual(new[] { "a-probe", "z-probe" }) && failures.Count == 0, "Per-owner delivery order");
        using var active = host.Plugins.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
        {
            Plugin plugin = active[i].Instance;
            string? observed = (string?)plugin.GetType().GetProperty(nameof(AdsProbe.Receipt))!.GetValue(plugin);
            Require(observed == "17/22/-3/0102030405060708/3501/25/True", "Actual managed payload disagrees");
        }

        void Reject(AdsInput value)
        {
            Require(notify(context, &value) == (int)NotificationStatus.InvalidInput, "malformed ADS wire row");
        }
    }

    private static void Require(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }

    private sealed class ProbeContext : AssemblyLoadContext
    {
        internal ProbeContext() : base(isCollectible: true) { }

        protected override Assembly? Load(AssemblyName name) =>
            name.FullName == typeof(Plugin).Assembly.FullName ? typeof(Plugin).Assembly : null;
    }

    private sealed class OwnedProbe(Type type) : IPluginSession<Plugin>
    {
        private Plugin? instance;
        public bool IsRetired { get; private set; }

        public Plugin Enable()
        {
            instance = (Plugin)(Activator.CreateInstance(type) ?? throw new InvalidOperationException("Missing probe instance."));
            instance.OnEnabled();
            return instance;
        }

        public void Retire()
        {
            instance?.OnDisabled();
            instance = null;
            IsRetired = true;
        }
    }
}

public sealed class AdsProbe : Plugin
{
    private IDisposable? subscription;
    public string? Receipt { get; private set; }

    public override void OnEnabled()
    {
        subscription = Events.Subscribe(PluginNotifications.FirearmAdsChanged, value =>
        {
            var player = value.Player;
            Receipt = FormattableString.Invariant($"{player.ConnectionId}/{player.NetId}/{player.PlayerId}/{player.Incarnation:x16}/{value.Serial}/{value.ItemType}/{value.Aimed}");
        });
    }

    public override void OnDisabled() => subscription?.Dispose();
}
