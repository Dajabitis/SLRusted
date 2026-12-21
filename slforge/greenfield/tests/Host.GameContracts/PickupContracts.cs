using System.Reflection;
using System.Runtime.Loader;
using SLForge.Greenfield.Game;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;
using Pickup = SLForge.Greenfield.Wire.ItemPickedUp;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class PickupContracts
{
    internal static void Run()
    {
        var costs = new List<string>();
        var errors = new List<string>();
        var host = new GameHost(ManagedNotificationSession.Bind,
            (id, operation, _) => costs.Add(id + ":" + operation),
            (id, operation, e) => errors.Add(id + ":" + operation + ":" + e.Message));
        try
        {
            host.Notifications.ItemPickedUp(new(-1, 0, -3, 0), 0, default, 0, false, default);
            throw new InvalidDataException("Even an empty roster must construct the committed pickup payload.");
        }
        catch (ArgumentOutOfRangeException) { }

        byte[] image = File.ReadAllBytes(typeof(PickupContracts).Assembly.Location);
        var loaded = new List<string>();
        const nint token = 611;
        ManagedEventOwner.Attach(token, host);
        TextWriter previousOut = Console.Out, previousError = Console.Error;
        using var output = new StringWriter();
        using var diagnostics = new StringWriter();
        try
        {
            Console.SetOut(output);
            Console.SetError(diagnostics);
            Load("z-last", typeof(InheritedPickupProbe));
            Load("h-hidden", typeof(HiddenPickupProbe));
            Load("a-fails", typeof(ThrowingPickupProbe));
            delegate* unmanaged[Cdecl]<nint, Pickup*, int> notify = &GameIngress.ItemPickedUp;
            var payload = new Pickup { ConnectionId = 0, NetId = 0, PlayerId = -3, Incarnation = 0, Serial = 65535,
                PreviousSerial = 65535, ItemType = 25, PreviousType = -100, PickupNetId = 61, Source = 3, FromLocker = 1, Reason = 9, Cause = 4 };
            Require(notify(token, null) == 1 && notify(0, &payload) == 2, "Null wire or absent owner.");
            Pickup x = payload; x.ConnectionId = -1; Reject(x);
            x = payload; x.Serial = 65536; Reject(x);
            x = payload; x.PreviousSerial = 65536; Reject(x);
            x = payload; x.FromLocker = -1; Reject(x);
            x = payload; x.FromLocker = 2; Reject(x);
            x = payload; x.Source = -1; Reject(x);
            x = payload; x.Source = 4; Reject(x);
            x = payload; x.Reason = -1; Reject(x);
            x = payload; x.Reason = 10; Reject(x);
            x = payload; x.Cause = -1; Reject(x);
            x = payload; x.Cause = 5; Reject(x);
            Require(output.ToString().Length == 0 && costs.Count == 0 && errors.Count == 0, "Invalid pickup entered a plugin.");
            Require(notify(token, &payload) == 0, "An accepted pickup must not require complete ADS identity.");
            string suffix = "0,0,-3,0,65535,25,61,1,3";
            string[] lines = output.ToString().Split(Environment.NewLine, StringSplitOptions.RemoveEmptyEntries);
            // Typed-only: one delivery per registered handler, per-plugin priority order,
            // load-order owner traversal, and no hidden duck-typed callback for h-hidden.
            Require(lines.SequenceEqual(new[] {
                    "a-fails:high:" + suffix, "a-fails:ordinary:" + suffix,
                    "z-last:high:" + suffix, "z-last:ordinary:" + suffix }),
                "Pickup payload, typed priority order or per-owner delivery changed.");
            Require(costs.SequenceEqual(new[] { "a-fails:item_picked_up", "z-last:item_picked_up" }) &&
                errors.Count == 0, "Neighbor delivery or per-owner accounting changed.");
            Require(diagnostics.ToString().Contains("a-fails] ERROR: ItemPickedUp handler failed:", StringComparison.Ordinal) &&
                diagnostics.ToString().Contains("expected pickup failure", StringComparison.Ordinal) &&
                diagnostics.ToString().Split(Environment.NewLine, StringSplitOptions.RemoveEmptyEntries)
                    .Count(line => line.StartsWith("[SLForge:", StringComparison.Ordinal)) == 1,
                "Throwing typed subscriber was not isolated and reported once.");

            void Reject(Pickup bad) => Require(notify(token, &bad) == 1, "Rejected pickup field was accepted.");
        }
        finally
        {
            Console.SetOut(previousOut);
            Console.SetError(previousError);
            Require(ManagedEventOwner.Retire(token) == GameOwnerStatus.Ok, "Pickup owner did not retire.");
            for (int i = loaded.Count - 1; i >= 0; i--) host.Plugins.Unload(loaded[i]);
        }

        void Load(string id, Type sample)
        {
            string entry = sample.FullName!;
            var source = new PluginImageSource(() => new Context(), context =>
            {
                using var stream = new MemoryStream(image, writable: false);
                return context.LoadFromStream(stream).GetType(entry, true)!;
            });
            host.Plugins.Load(id, source);
            loaded.Add(id);
        }
    }

    private static void Require(bool ok, string error)
    {
        if (!ok) throw new InvalidDataException(error);
    }

    private sealed class Context : AssemblyLoadContext
    {
        internal Context() : base(isCollectible: true) { }
        protected override Assembly? Load(AssemblyName name) =>
            name.FullName == typeof(Plugin).Assembly.FullName ? typeof(Plugin).Assembly : null;
    }
}

public abstract class PickupProbeBase : Plugin
{
    private static readonly Func<object?> ReadTag = typeof(SlForgeNative)
        .GetProperty("SubscriptionTag", BindingFlags.Static | BindingFlags.NonPublic)!.GetGetMethod(true)!.CreateDelegate<Func<object?>>();
    private object? enabledOwner;
    private int enabledThread;

    protected virtual bool ThrowAfterHigh => false;

    public override void OnEnabled()
    {
        enabledOwner = ReadTag() ?? throw new InvalidOperationException("Missing activation owner.");
        enabledThread = Environment.CurrentManagedThreadId;
        Events.ItemPickedUp(value => Trace("ordinary", value));
        Events.ItemPickedUp(value =>
        {
            Trace("high", value);
            if (ThrowAfterHigh) throw new InvalidOperationException("expected pickup failure");
        }, priority: 5);
    }

    private void Trace(string channel, ItemPickedUpEvent value)
    {
        if (!ReferenceEquals(enabledOwner, ReadTag()) || enabledThread != Environment.CurrentManagedThreadId)
            throw new InvalidOperationException("Pickup changed generation or owner thread.");
        Console.WriteLine(FormattableString.Invariant(
            $"{Id}:{channel}:{value.ConnectionId},{value.NetId},{value.PlayerId},{value.PlayerIncarnation},{value.Serial},{(int)value.ItemType},{value.PickupNetId},{(value.FromLocker ? 1 : 0)},{(int)value.Source}"));
    }
}

public sealed class InheritedPickupProbe : PickupProbeBase { }

public sealed class ThrowingPickupProbe : PickupProbeBase
{
    protected override bool ThrowAfterHigh => true;
}

public sealed class HiddenPickupProbe : Plugin
{
    public override void OnEnabled() { }
    public void OnItemPickedUp(ItemPickedUpEvent value) => throw new InvalidOperationException("A hidden method is not a typed subscription.");
}
