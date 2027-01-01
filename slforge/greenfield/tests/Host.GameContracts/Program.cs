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
    private static void VerifyPluginNames()
    {
        (string Shown, string Expected)[] cases =
        [
            (GameIngress.Describe("Hello", new Version(1, 2, 0, 0), "Someone", "HelloPlugin"), "Hello 1.2.0 by Someone"),
            (GameIngress.Describe("Hello", new Version(1, 2, 3, 4), "HelloPlugin", "HelloPlugin"), "Hello 1.2.3.4"),
            (GameIngress.Describe("Two\nlines", new Version(1, 0), "", null), "Two lines 1.0"),
        ];
        foreach (var (shown, expected) in cases)
            if (shown != expected) throw new InvalidOperationException($"'{shown}' instead of '{expected}'.");
        Console.WriteLine("PASS: enabled plugins are listed with their version and author");
    }

    private static void Main(string[] args)
    {
        if (args is ["--shared-contracts", var root, var fixture, var contract])
        {
            SharedContractTests.Run(root, fixture, contract);
            return;
        }
        if (args is ["--production-startup", ..])
        {
            try { ProductionStartupContracts.Run(args); }
            catch (Exception failure)
            {
                Console.Error.WriteLine(failure);
                Environment.ExitCode = 1;
            }
            return;
        }
        if (args is ["--sidecar-admission", ..])
        {
            ProductionStartupContracts.RunSidecarAdmission(args);
            return;
        }
        if (args is ["--partial-enable-rollback", ..])
        {
            CheckPartialEnableRollback(args);
            return;
        }
        if (args is ["--mixed-packages", ..])
        {
            MixedPackageContracts.Run(args);
            return;
        }
        if (args is ["--empty-roster", var scope])
        {
            EmptyRosterContracts.Run(scope);
            return;
        }
        if (args is ["--plugin-names"])
        {
            VerifyPluginNames();
            return;
        }
        if (args is ["--utf8-ingress-status"])
        {
            EmptyRosterContracts.RunUtf8IngressStatus();
            return;
        }
        if (args is ["--feature-read-prefixes"])
        {
            VerifyFeatureReadPrefixes();
            return;
        }
        if (args is ["--scoped-native-list-copy"])
        {
            VerifyScopedNativeListCopy();
            return;
        }
        if (args is ["--scoped-native-read-semantics"])
        {
            VerifyScopedNativeReadSemantics();
            return;
        }
        if (args is ["--healed-interest"])
        {
            HealedInterestContracts.Run();
            return;
        }
        if (args is ["--command-dispatch-core"])
        {
            CommandDispatchContracts.Run();
            return;
        }
        if (args is ["--method-costs"])
        {
            MethodCostContracts.Run();
            return;
        }
        if (args is ["--managed-services"])
        {
            ManagedServiceContracts.Run();
            return;
        }
        if (args is ["--before-role-change-decision"])
        {
            BeforeRoleChangeContracts.Run();
            return;
        }
        if (args is ["--pickup-wire"])
        {
            PickupContracts.Run();
            return;
        }
        if (args is ["--aim-counter-reload", var package, var digest] && Path.IsPathFullyQualified(package))
        {
            VerifyAimCounterPackage(package, digest);
            return;
        }
        if (args is ["--retired-reload"])
        {
            RetiredReloadContracts.Run();
            return;
        }
        if (args.Length != 0) throw new ArgumentException("Unknown game contract selector or missing absolute package scope.");

        var failures = new List<Exception>();
        var attempts = new List<string>();
        var host = new GameHost((_, type) => new OwnedProbe(type), (id, _, _) => attempts.Add(id), (_, _, error) => failures.Add(error));
        var source = CreateObserverSource();
        host.Plugins.Load("z-probe", source);
        host.Plugins.Load("a-probe", source);
        const nint token = 17; // Stands in for the trusted native issuer.
        ManagedEventOwner.Attach(token, host);
        try
        {
            GameEventOfferChecks.Verify(token, hasInterestPublisher: false);
            VerifyAds(host, token, attempts, failures);
            VerifyOwnerLifecycle(host, token);
            Console.WriteLine("PASS: game event offers, owner retirement and typed ADS delivery");
        }
        finally
        {
            Require(ManagedEventOwner.Retire(token) == GameOwnerStatus.Ok, "Primary owner retired");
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

    private static void VerifyOwnerLifecycle(GameHost primary, nint primaryId)
    {
        const nint secondId = 29;
        var secondary = new GameHost((_, _) => throw new InvalidOperationException(), (_, _, _) => { }, (_, _, _) => { });
        ManagedEventOwner.Attach(secondId, secondary);
        delegate* unmanaged[Cdecl]<nint, int> retire = &GameIngress.RetireGameEvents;
        Require(ManagedEventOwner.TryEnter(secondId, out var second) &&
            ReferenceEquals(second!.Notifications, secondary.Notifications), "Second host selected independently");
        try
        {
            Require(retire(secondId) == (int)GameOwnerStatus.BusyRetiring, "Reentrant retirement refuses to block");
            Require(!ManagedEventOwner.TryEnter(secondId, out _), "Closing owner rejects new callbacks");
            Require(ManagedEventOwner.TryEnter(primaryId, out var first) &&
                ReferenceEquals(first!.Notifications, primary.Notifications), "Retiring one host does not close its neighbor");
            first!.Exit();
        }
        finally { second!.Exit(); }
        Require(retire(secondId) == (int)GameOwnerStatus.Ok, "Retirement after drain");
        Require(retire(secondId) == (int)GameOwnerStatus.UnknownOwner, "Stale retirement");
        Require(!ManagedEventOwner.TryEnter(secondId, out _) && !ManagedEventOwner.TryEnter(-1, out _),
            "Stale/unknown tokens never enter");

        bool wrongThreadRejected = false;
        var wrongThread = new Thread(() =>
        {
            if (ManagedEventOwner.TryEnter(primaryId, out _)) return;
            if (ManagedEventOwner.Retire(primaryId) != GameOwnerStatus.UnknownOwner) return;
            wrongThreadRejected = true;
        });
        wrongThread.Start();
        wrongThread.Join();
        Require(wrongThreadRejected, "The same numeric token is not an owner on another thread");
        try
        {
            ManagedEventOwner.Attach(primaryId, secondary);
            throw new Exception("Duplicate live ID was accepted.");
        }
        catch (InvalidOperationException) { }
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
        subscription = Events.Firearm.FirearmAdsChanged(value =>
        {
            var player = value.Player;
            Receipt = FormattableString.Invariant($"{player.ConnectionId}/{player.NetId}/{player.PlayerId}/{player.Incarnation:x16}/{value.Serial}/{value.ItemType}/{value.Aimed}");
        });
    }

    public override void OnDisabled() => subscription?.Dispose();
}
