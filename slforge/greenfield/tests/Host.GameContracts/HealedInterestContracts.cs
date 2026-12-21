using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;
using Healed = SLForge.Greenfield.Wire.PlayerHealed;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class HealedInterestContracts
{
    private const nint First = 7301;
    private const nint Second = 7302;
    private static readonly List<(nint Token, ulong Mask)> publications = new();
    private static readonly List<string> failures = new();
    private static nint rejectNext;
    private static bool rejectPublications;
    private static int ownerThread;

    internal static void Run()
    {
        ownerThread = Environment.CurrentManagedThreadId;
        GameHost one = Host(11);
        GameHost two = Host(12);
        delegate* unmanaged[Cdecl]<nint, int> flush = &GameIngress.FlushEventInterest;
        ManagedEventOwner.Attach(First, one);
        ManagedEventOwner.Attach(Second, two);
        try
        {
            Expect((First, 0), (Second, 0));
            Need(Offer(First) && Offer(Second), "A live host with a publisher must offer Healed.");
            Need(ManagedEventOwner.StopHost(First) == GameOwnerStatus.UnknownOwner &&
                 ManagedEventOwner.EnterOwnerWork(First, out _, out _) == GameOwnerStatus.UnknownOwner,
                "Ad hoc event attachment took installed-host lifecycle or owner-work ownership.");
            CheckWire(First);
            GameHost previous = new(ManagedNotificationSession.Bind, static (_, _, _) => { }, static (_, _, _) => { });
            ManagedEventOwner.Attach(7303, previous);
            try { Need(!Offer(7303), "Healed was advertised without a native interest publisher."); }
            finally { Need(ManagedEventOwner.Retire(7303) == GameOwnerStatus.Ok, "old owner retirement"); }

            one.Plugins.Load("switch", Program.CreateProbeSource(typeof(ToggleHealedProbe)));
            two.Plugins.Load("neighbor", Program.CreateProbeSource(typeof(InheritedHealedProbe)));
            Expect((Second, 4));
            Action<bool> toggle = BindToggle(one);
            Task.Run(() => toggle(true)).GetAwaiter().GetResult();
            Expect();
            Need(Task.Run(() => Flush(First)).GetAwaiter().GetResult() == (int)GameOwnerStatus.UnknownOwner,
                "A foreign thread applied subscription changes.");
            Need(flush(First) == 0, "Owner poll refused.");
            Expect((First, 4));
            Task.Run(() => toggle(false)).GetAwaiter().GetResult();
            Expect();
            Need(flush(First) == 0, "Owner drain refused.");
            Expect((First, 0));

            FailsToLoad(one, typeof(FailedHealedSubscription));
            Expect((First, 4), (First, 0));
            FailsToLoad(one, typeof(UnadmittedHealedOverride));
            Expect();
            Need(Deliver(Second) == 0 && Count(two) == 1, "Failed enable damaged neighbor or its generation.");
            rejectNext = First;
            toggle(true);
            Expect();
            Need(rejectNext == 0 && failures.SequenceEqual(new[] { "<host>:publish_event_interest" }),
                "Committed subscription did not report the failed reverse acknowledgment.");
            // A failed native update must not strand the registration: the caller still owns its token.
            toggle(false);
            Expect((First, 0));
            toggle(true);
            Expect((First, 4));
            Need(Deliver(First) == 0 && Count(one) == 1, "Real typed delivery failed.");

            PluginGeneration generation;
            using (var active = one.Plugins.EnterCallbacks()) generation = active[0].Owner;
            rejectNext = First;
            try { one.Plugins.Unload("switch"); throw new InvalidDataException("A rejected mask was acknowledged."); }
            catch (InvalidOperationException failure) when (failure.Message.Contains("was not released", StringComparison.Ordinal)) { }
            Need(First != rejectNext, "The injected nonzero ACK was not consumed.");
            Expect();
            Need(CountActive(one) == 0, "Retiring plugin remained callable.");
            Need(!one.Plugins.TrySealEmptyRoster(), "An unacknowledged generation was mistaken for a permanently empty roster.");
            try { one.Plugins.CompleteRetirement(generation); throw new InvalidDataException("Released before a successful retry."); }
            catch (InvalidOperationException) { }
            Need(flush(First) == 0, "Owner poll did not retry failed interest removal.");
            Expect((First, 0));
            one.Plugins.CompleteRetirement(generation);
            Need(Deliver(Second) == 0 && Count(two) == 2, "Unrelated real owner was not retained.");
            two.Plugins.Unload("neighbor");
            Expect((Second, 0));
        }
        finally
        {
            Need(ManagedEventOwner.Retire(First) == GameOwnerStatus.Ok && ManagedEventOwner.Retire(Second) == GameOwnerStatus.Ok,
                "Event owners did not retire.");
            one.RevokeNativeReads();
            two.RevokeNativeReads();
        }
        Need(flush(First) == (int)GameOwnerStatus.UnknownOwner && Deliver(First) == (int)NotificationStatus.HostError,
            "Retired owner still accepted work.");
        Expect();
        VerifyInstalledRetirement();
        VerifyPreStopPublicationFailure();
        Console.WriteLine("PASS: optional Healed offer, typed subscribers, owner-thread poll, activation rollback, retained neighbor, acknowledged stop and stale retirement");
    }

    private static void VerifyInstalledRetirement()
    {
        GameHost host = Host(13);
        ManagedEventOwner owner = ManagedEventOwner.BeginStart(First, host, new NativePluginCost());
        Expect((First, 0));
        host.Plugins.Load("observer", Program.CreateProbeSource(typeof(InheritedHealedProbe)));
        Expect((First, 4));
        owner.CompleteStart();

        rejectNext = First;
        delegate* unmanaged[Cdecl]<nint, int> stop = &GameIngress.StopGameHost;
        Need(stop(First) == (int)GameOwnerStatus.InternalError, "Stop lost a refused interest update.");
        Expect();
        Need(host.Plugins.HasPendingRetirements && Flush(First) == (int)GameOwnerStatus.BusyRetiring,
            "An unacknowledged retirement was released or accepted a normal poll.");
        Need(stop(First) == (int)GameOwnerStatus.Ok && !host.Plugins.HasPendingRetirements,
            "Stop did not retry publication and retire the original generation.");
        Expect((First, 0));
        Need(stop(First) == (int)GameOwnerStatus.UnknownOwner, "Retired owner remained installed.");

        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        SLForge.Greenfield.Wire.Events sentinel = new() { Bytes = 32, Major = 7 };
        Need(get(First, &sentinel, (nuint)sizeof(SLForge.Greenfield.Wire.Events)) == (int)GameOwnerStatus.UnknownOwner &&
             sentinel.Bytes == 32 && sentinel.Major == 7 && sentinel.PlayerHealed == null,
            "The retired owner changed output or advertised an old Healed route.");
    }

    private static void VerifyPreStopPublicationFailure()
    {
        GameHost host = Host(14);
        ManagedEventOwner owner = ManagedEventOwner.BeginStart(First, host, new NativePluginCost());
        Expect((First, 0));
        host.Plugins.Load("subscriber", Program.CreateProbeSource(typeof(ToggleHealedProbe)));
        host.Plugins.Load("independent", Program.CreateProbeSource(typeof(ToggleHealedProbe)));
        owner.CompleteStart();

        Plugin subscriber, independent;
        using (var active = host.Plugins.EnterCallbacks())
        {
            independent = active[0].Instance;
            subscriber = active[1].Instance;
        }
        var toggle = subscriber.GetType().GetMethod(nameof(ToggleHealedProbe.SetSubscribed))!
            .CreateDelegate<Action<bool>>(subscriber);
        // Off-thread change leaves the first shutdown publication dirty.
        Task.Run(() => toggle(true)).GetAwaiter().GetResult();

        delegate* unmanaged[Cdecl]<nint, int> stop = &GameIngress.StopGameHost;
        rejectPublications = true;
        try
        {
            Need(stop(First) == (int)GameOwnerStatus.InternalError, "Stop lost the publication failure.");
            Need(CountActive(host) == 0 && host.Plugins.HasPendingRetirements,
                "A failed pre-stop publication blocked plugin shutdown or released an unacknowledged generation.");
            Need(Disabled(subscriber) == 1 && Disabled(independent) == 1, "Shutdown did not advance for both plugins.");
            Need(Flush(First) == (int)GameOwnerStatus.BusyRetiring, "Normal polling reopened a closing host.");
            Expect();
        }
        finally
        {
            rejectPublications = false;
            Need(stop(First) == (int)GameOwnerStatus.Ok, "Stop did not recover after publication resumed.");
        }

        Expect((First, 0));
        Need(!host.Plugins.HasPendingRetirements && Disabled(subscriber) == 1 && Disabled(independent) == 1,
            "Recovering the host reran plugin shutdown or left a pending generation.");
        Need(stop(First) == (int)GameOwnerStatus.UnknownOwner, "A fully retired host was still installed.");

        static int Disabled(Plugin plugin) =>
            (int)plugin.GetType().GetProperty(nameof(ToggleHealedProbe.DisableCount))!.GetValue(plugin)!;
    }

    private static GameHost Host(nint readToken)
    {
        Services table = new() { Bytes = (uint)sizeof(Services), Major = Services.ContractMajor, SetEventInterestWord = &SetWord };
        return GameHost.WithNativeReads(readToken, &table, table.Bytes, static (_, _, _) => { },
            static (id, operation, _) => failures.Add($"{id}:{operation}"));
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int SetWord(nint token, uint index, ulong bits)
    {
        if (Environment.CurrentManagedThreadId != ownerThread || token != First && token != Second)
            return (int)InterestStatus.UnknownOwner;
        if (index != 0 || bits is not (0 or 4)) return (int)InterestStatus.InvalidArgument;
        if (rejectPublications) return (int)InterestStatus.InvalidArgument;
        if (token == rejectNext) { rejectNext = 0; return (int)InterestStatus.InvalidArgument; }
        publications.Add((token, bits));
        return (int)InterestStatus.Ok;
    }

    private static bool Offer(nint token)
    {
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        SLForge.Greenfield.Wire.Events offered = default;
        Need(get(token, &offered, (nuint)sizeof(SLForge.Greenfield.Wire.Events)) == 0 && offered.HasRequired, "Cannot read events.");
        return offered.PlayerHealed != null;
    }

    private static int Flush(nint token)
    {
        delegate* unmanaged[Cdecl]<nint, int> flush = &GameIngress.FlushEventInterest;
        return flush(token);
    }

    private static int Deliver(nint token)
    {
        var row = new Healed { ConnectionId = 17, NetId = 0, PlayerId = -3, Incarnation = 0, Amount = 1.5f, HealthAfter = 7.25f };
        delegate* unmanaged[Cdecl]<nint, Healed*, int> notify = &GameIngress.PlayerHealed;
        return notify(token, &row);
    }

    private static void CheckWire(nint token)
    {
        delegate* unmanaged[Cdecl]<nint, Healed*, int> invoke = &GameIngress.PlayerHealed;
        Need(invoke(token, null) == 1 && Deliver(token) == 0, "Empty collection or valid zero identity changed.");
        Healed row = default;
        row.ConnectionId = -1;
        Need(invoke(8888, &row) == 2, "Unknown owner must be rejected before examining a non-null malformed row.");
        Need(invoke(token, &row) == 1, "Invalid connection accepted.");
        foreach (float invalid in new float[] { -1, float.NaN, float.NegativeInfinity, float.PositiveInfinity })
        {
            row = default; row.Amount = invalid;
            Need(invoke(token, &row) == 1, "Invalid amount accepted.");
            row = default; row.HealthAfter = invalid;
            Need(invoke(token, &row) == 1, "Invalid final health accepted.");
        }
    }

    private static void FailsToLoad(GameHost host, Type type)
    {
        try { host.Plugins.Load("failed", Program.CreateProbeSource(type)); throw new InvalidDataException("Expected failed enable."); }
        catch (InvalidOperationException error) when (error.Message == "expected partial enable") { }
    }

    private static Action<bool> BindToggle(GameHost host)
    {
        using var active = host.Plugins.EnterCallbacks();
        var plugin = active[0].Instance;
        return plugin.GetType().GetMethod("SetSubscribed", BindingFlags.Public | BindingFlags.Instance)!.CreateDelegate<Action<bool>>(plugin);
    }

    private static int Count(GameHost host)
    {
        using var active = host.Plugins.EnterCallbacks();
        var plugin = active[0].Instance;
        return (int)plugin.GetType().GetProperty("Count")!.GetValue(plugin)!;
    }

    private static int CountActive(GameHost host) { using var active = host.Plugins.EnterCallbacks(); return active.Count; }

    private static void Expect(params (nint, ulong)[] expected)
    {
        Need(publications.SequenceEqual(expected), $"Incorrect owner mask transitions: {string.Join(", ", publications)}.");
        publications.Clear();
    }

    private static void Need(bool condition, string message)
    {
        if (!condition) throw new InvalidDataException(message);
    }
}

public sealed class ToggleHealedProbe : Plugin
{
    private IDisposable? subscription;
    public int Count { get; private set; }
    public int DisableCount { get; private set; }
    public override void OnEnabled() { }
    public override void OnDisabled() => DisableCount++;
    public void SetSubscribed(bool value)
    {
        if (value) subscription ??= Events.Player.Healed(_ => Count++);
        else { subscription?.Dispose(); subscription = null; }
    }
}

public abstract class VirtualHealedProbe : Plugin
{
    public int Count { get; private set; }
    public override void OnEnabled() => Events.Player.Healed(_ => Count++);
}

public sealed class InheritedHealedProbe : VirtualHealedProbe { }

public sealed class FailedHealedSubscription : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Healed(static _ => { });
        throw new InvalidOperationException("expected partial enable");
    }
}

public sealed class UnadmittedHealedOverride : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Died(static _ => { });
        throw new InvalidOperationException("expected partial enable");
    }
}
