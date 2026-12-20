using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Plugin;
using WireHandle = SLForge.Greenfield.Wire.EntityHandle;

namespace SLForge.Greenfield.GameContracts;

public sealed class ReadyViewProbe : Plugin
{
    private int adsCallbacks;

    public override void OnEnabled() =>
        Events.Subscribe(PluginNotifications.FirearmAdsChanged, RecordAds);

    private void RecordAds(FirearmAdsChangedEvent edge)
    {
        var player = edge.Player;
        Console.WriteLine(FormattableString.Invariant($"GREENFIELD_ADS_CALLBACK conn={player.ConnectionId} net={player.NetId} player={player.PlayerId} inc={player.Incarnation} item_type={edge.ItemType} serial={edge.Serial} aimed={(edge.Aimed ? 1 : 0)} count={++adsCallbacks}"));
    }

    public bool TryRead(uint id, uint generation, out Vector3 position) =>
        Context.PlayerViews.TryGetEffectiveViewPosition(new SLForge.SDK.EntityHandle(id, generation), out position);
}

internal static unsafe partial class Program
{
    internal delegate bool ReadView(uint id, uint generation, out Vector3 position);

    private static int nativeReadCalls;
    private static int nativeReadStatus;
    private static nint lastToken;
    private static WireHandle lastHandle;

    private static void VerifyScopedNativeReadSemantics()
    {
        const string id = "ready-view";
        var complete = new Services { Bytes = (uint)sizeof(Services), Major = Services.ContractMajor,
            TryGetEffectiveViewPosition = &ReadFixturePosition };
        uint* shortTable = stackalloc uint[2] { 8, Services.ContractMajor };
        var first = GameHost.WithNativeReads(101, &complete, (nuint)sizeof(Services), IgnoreCost, FailCallback);
        var second = GameHost.WithNativeReads(202, &complete, (nuint)sizeof(Services), IgnoreCost, FailCallback);
        var absent = GameHost.WithNativeReads(303, shortTable, 8, IgnoreCost, FailCallback);
        var withoutNative = new GameHost(ManagedNotificationSession.Bind, IgnoreCost, FailCallback);
        try
        {
            foreach (var host in new[] { first, second, absent, withoutNative })
            {
                host.Plugins.Load(id, CreateProbeSource(typeof(ReadyViewProbe)));
            }
            ReadView a = BindReadyRead(first, id);
            ReadView b = BindReadyRead(second, id);
            ReadView old = BindReadyRead(absent, id);
            ReadView managed = BindReadyRead(withoutNative, id);
            Require(!old(17, 4, out var unavailable) && unavailable == Vector3.Zero, "absent optional slot");
            Require(!managed(17, 4, out unavailable) && unavailable == Vector3.Zero, "managed-only host cannot provide a native read");
            Require(nativeReadCalls == 0, "missing read entered provider");

            Require(a(17, 4, out var position) && position == new Vector3(101, 2, 3) && lastToken == 101 &&
                lastHandle.Id == 17 && lastHandle.Generation == 4, "first game token, actual handle and copied fields");
            Require(b(21, 6, out position) && position == new Vector3(202, 2, 3) && lastToken == 202 &&
                lastHandle.Id == 21 && lastHandle.Generation == 6, "second game used its own token");
            nativeReadStatus = 2;
            Require(!a(17, 4, out position) && position == Vector3.Zero, "unavailable did not publish provider output");
            nativeReadStatus = 1;
            Expect(() => a(17, 4, out position), x => x is GameApiUnavailableException { Reason: GameApiUnavailableReason.ContextRejected });
            Require(position == Vector3.Zero, "context rejection exposed output");
            nativeReadStatus = 3;
            Expect(() => a(17, 4, out position), x => x is GameApiArgumentException);
            Require(position == Vector3.Zero, "invalid argument exposed output");
            nativeReadStatus = 5;
            Expect(() => a(17, 4, out position), x => x is GameApiCallException { NativeStatus: 5 });
            Require(position == Vector3.Zero, "unknown status exposed output");

            nativeReadStatus = 0;
            int before = nativeReadCalls;
            Task.Factory.StartNew(() => Expect(() => b(21, 6, out _),
                x => x is GameApiUnavailableException { Reason: GameApiUnavailableReason.WrongThread }),
                CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default).GetAwaiter().GetResult();
            Require(nativeReadCalls == before, "wrong thread entered provider");
            first.Plugins.Reload(id, CreateProbeSource(typeof(ReadyViewProbe)));
            Expect(() => a(17, 4, out _), x => x is GameApiUnavailableException { Reason: GameApiUnavailableReason.ContextRejected });
            Require(nativeReadCalls == before, "retired plugin called provider");
            var fresh = BindReadyRead(first, id);
            Require(fresh(17, 4, out position) && position.X == 101, "new generation did not acquire its instance");
            first.RevokeNativeReads();
            before = nativeReadCalls;
            Expect(() => fresh(17, 4, out _), x => x is GameApiUnavailableException { Reason: GameApiUnavailableReason.ContextRejected });
            Require(nativeReadCalls == before && b(21, 6, out position) && position.X == 202, "revocation affected neighboring game");
            first.RevokeNativeReads();
            Console.WriteLine("PASS: scoped SDK reads; two owners; optional/0/1/2/3/5; generation, thread and provider revocation");
        }
        finally
        {
            foreach (var host in new[] { first, second, absent, withoutNative })
            {
                try { UnloadIfActive(host, id); }
                finally { host.RevokeNativeReads(); }
            }
        }
    }

    internal static ReadView BindReadyRead(GameHost host, string id)
    {
        using var active = host.Plugins.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
        {
            var entry = active[i];
            if (entry.Owner.Id == id)
            {
                return entry.Instance.GetType().GetMethod(nameof(ReadyViewProbe.TryRead))!.CreateDelegate<ReadView>(entry.Instance);
            }
        }
        throw new InvalidOperationException($"Missing active read fixture {id}.");
    }

    private static void Expect(Action operation, Func<Exception, bool> matches)
    {
        try { operation(); }
        catch (Exception error) when (matches(error)) { return; }
        throw new InvalidOperationException("The read was not rejected as expected.");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ReadFixturePosition(nint token, WireHandle player, Vec3f* result)
    {
        nativeReadCalls++;
        lastToken = token;
        lastHandle = player;
        if (result == null) return 3;
        *result = new Vec3f { X = (int)token, Y = 2, Z = 3 };
        return nativeReadStatus;
    }

    private static void IgnoreCost(string id, string operation, long ticks) { }
    private static void FailCallback(string id, string operation, Exception error) => throw new InvalidOperationException(operation, error);
}
