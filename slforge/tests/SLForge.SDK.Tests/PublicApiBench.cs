using System.Diagnostics;
using SLForge.SDK;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;
using SLForge.SDK.Native;
using SLForge.SDK.World;

internal static unsafe partial class Program
{
    // Same semantics and stubs, different public entry points. Registration and setup
    // are not timed. Joined includes posting, disposal guard (new), owner drain, identity
    // resolution, broadcast, role lookup and grant. Damage reuses a prebuilt event.
    sealed class Baseline : Plugin
    {
        public override void OnEnabled()
        {
            // dx-begin:cs-old
            Events.Player.JoinedSnapshot(ev =>
            {
                var id = ev.IncarnationIdentity;
                if (!id.IsComplete) return;
                TryPostToOwner(() =>
                {
                    if (!id.TryResolve(out var player)) return;
                    player.SendBroadcast("Welcome!", 5);
                    if (player.IsAlive) player.Inventory.Give(ItemTypeId.Medkit);
                });
            });
            Events.Player.Hurting(ev =>
            {
                if (ev.Damage > 0) ev.SetDamage(ev.Damage * 0.5);
            });
            // dx-end:cs-old
        }
        public override void OnDisabled() { }
    }

    sealed class Facade : Plugin
    {
        public override void OnEnabled()
        {
            // dx-begin:cs-new
            Events.Player.Joined(ev =>
            {
                ev.Player.Broadcast("Welcome!", 5);
                if (ev.Player.IsAlive) ev.Player.Inventory.Add(ItemTypeId.Medkit);
            });
            Events.Player.Hurting(ev =>
            {
                if (ev.Damage > 0) ev.Damage *= 0.5;
            });
            // dx-end:cs-new
        }
        public override void OnDisabled() { }
    }

    static void BenchPublicApi()
    {
        SlForgeGame.SetApi(CreateTable());
        SlForgeGame.SetPlayerApi(PlayerTable());
        SetGameplayTable();
        var baseline = new Baseline();
        var facade = new Facade();
        baseline.OnEnabled();
        facade.OnEnabled();
        var player = new PlayerEvent(ConnectionId, NetId, PlayerId, 7);
        var hit = new BeforeDamageEvent(ConnectionId, null, 10.0);
        const int rounds = 7;

        void Damage(Plugin plugin)
        {
            hit.RestoreState(10, false);
            plugin.DispatchDamageTyped(hit);
            if (hit.Damage != 5 || hit.IsCancelled) throw new InvalidOperationException("Bad damage");
        }
        void Join(Plugin plugin)
        {
            int before = medkitsGiven;
            lastBroadcastText = null;
            plugin.DispatchPlayerTyped(2, player);
            if (!plugin.OwnerWork.DrainOne(out var ex) || ex != null || lastBroadcastText != "Welcome!"
                || medkitsGiven != before + 1)
                throw new InvalidOperationException("Bad owner delivery", ex);
        }
        void Compare(string name, Action<Plugin> operation, int count)
        {
            for (var i = 0; i < 10_000; ++i) { operation(baseline); operation(facade); }
            var timings = new[] { new double[rounds], new double[rounds] };
            var bytes = new[] { new double[rounds], new double[rounds] };
            var calls = new[] { new double[rounds], new double[rounds] };
            for (var round = 0; round < rounds; ++round)
                for (int pass = 0; pass < 2; ++pass)
                {
                    int order = (round + pass) % 2;
                    Plugin plugin = order == 0 ? baseline : facade;
                    long initialBytes = GC.GetAllocatedBytesForCurrentThread();
                    int initialCalls = nativeCalls;
                    var start = Stopwatch.GetTimestamp();
                    for (int i = 0; i < count; ++i) operation(plugin);
                    long elapsed = Stopwatch.GetTimestamp() - start;
                    bytes[order][round] = (GC.GetAllocatedBytesForCurrentThread() - initialBytes) / (double)count;
                    calls[order][round] = (nativeCalls - initialCalls) / (double)count;
                    timings[order][round] = elapsed * 1e9 / Stopwatch.Frequency / count;
                }
            if (!calls[0].SequenceEqual(calls[1])) throw new InvalidOperationException("Unequal stub workloads");
            for (int i = 0; i < 2; ++i)
            {
                Array.Sort(timings[i]);
                Array.Sort(bytes[i]);
                Array.Sort(calls[i]);
                Console.WriteLine(FormattableString.Invariant(
                    $"SLFORGE_DX_CS event={name} mode={(i == 0 ? "old" : "new")} rounds={rounds} iterations={count} median_ns={timings[i][3]:F2} min_ns={timings[i][0]:F2} max_ns={timings[i][^1]:F2} bytes_per_op={bytes[i][3]:F2} stub_calls={calls[i][3]:F1}"));
            }
        }
        Compare("damage", Damage, 100_000);
        Compare("join", Join, 20_000);
        Console.WriteLine("SLFORGE_DX_CS_VERIFIED");
        SlForgeGame.Reset();
    }

    sealed class SenderProbe : Plugin
    {
        public override void OnEnabled() { }
        public override void OnDisabled() { }
        public bool Queue(PluginCommandContext command, Action<Player> action,
            CancellationToken cancellation = default) => TryPostForSender(command, action, cancellation);
    }

    static void PublicPlayerTests(Player player)
    {
        var sender = new SenderProbe();
        PluginCommandContext As(CommandSenderKind kind, ulong life = 7, int? conn = ConnectionId) =>
            new("rp-status", [], kind, conn, life);
        var client = As(CommandSenderKind.ClientConsole);
        int deliveries = 0;
        void Sent(Player result) { Check(result == player, "same live player"); deliveries++; }
        Check(!sender.Queue(As(CommandSenderKind.Query), Sent)
            && !sender.Queue(As(CommandSenderKind.ServerConsole), Sent)
            && !sender.Queue(As(CommandSenderKind.RemoteAdmin, 0), Sent)
            && !sender.Queue(As(CommandSenderKind.RemoteAdmin, conn: null), Sent)
            && !sender.Queue(client, Sent, new CancellationToken(true))
            && !sender.OwnerWork.HasPending, "refuse missing/non-player/cancelled senders before queueing");
        Check(sender.Queue(As(CommandSenderKind.RemoteAdmin, 6), Sent)
            && sender.OwnerWork.DrainOne(out var staleError) && staleError == null && deliveries == 0,
            "stale sender not rebound");
        Check(sender.Queue(client, Sent) && deliveries == 0
            && sender.OwnerWork.DrainOne(out var senderError) && senderError == null && deliveries == 1,
            "client-console sender in owner drain only");
        Check(sender.Queue(client, Sent), "queued before retirement");
        sender.OwnerWork.Stop();
        Check(!sender.Queue(client, Sent) && !sender.OwnerWork.DrainOne() && deliveries == 1,
            "stopped plugin drops and refuses sender work");
        Check(Player.Get(PlayerId) == player && Player.Get(PlayerId.ToString()) == player
            && Player.List.Contains(player), "public numeric RA lookup");
        Check(!Player.TryGet(" ", out _) && Player.Find((string?)null) is null && Player.Find(-100) is null,
            "nullable/blank and missing players");
        Check(Server.PlayerCount == Server.Players.Count && Server.Players.Contains(player),
            "count-only host probe and server listing agree");
        var names = new Players.NameMatches();
        names.Add(default, "FinorA", "Finor");
        names.Add(default, "FinorB", "Finor");
        Check(!names.TryGet(out _), "ambiguous prefix rejected");
        names.Add(player, "Finor", "Finor");
        Check(names.TryGet(out var exact) && exact == player, "exact match beats earlier ambiguous prefixes");
        names.Add(default, "FINOR", "Finor");
        Check(!names.TryGet(out _), "duplicate exact matches rejected");

        var plugin = new CountingPlugin();
        int seen = 0;
        var joined = new PlayerEvent(ConnectionId, NetId, PlayerId, 7);
        var token = plugin.Events.Player.Joined(ev => { if (ev.Player == player) ++seen; });
        plugin.DispatchPlayerTyped(2, joined with { PlayerIncarnation = 0 });
        plugin.DispatchPlayerTyped(2, joined with { NetId = 0 });
        Check(!plugin.OwnerWork.HasPending, "incomplete joins never degrade to raw connection lookup");
        plugin.DispatchPlayerTyped(2, joined with { PlayerIncarnation = 6 });
        Check(plugin.OwnerWork.DrainOne(out var error) && error is null && seen == 0, "stale join skipped");
        plugin.DispatchPlayerTyped(2, joined);
        Check(seen == 0 && plugin.OwnerWork.DrainOne(out error) && error is null && seen == 1, "deferred live join");
        plugin.DispatchPlayerTyped(2, joined);
        token.Dispose();
        Check(plugin.OwnerWork.DrainOne(out error) && error is null && seen == 1, "disposed queued handler skipped");
        plugin.Events.Player.Joined(_ => ++seen);
        plugin.DispatchPlayerTyped(2, joined);
        plugin.OwnerWork.Stop();
        Check(!plugin.OwnerWork.DrainOne() && seen == 1, "unload discards pending lifecycle actions");

        var identity = BeforeDamageEvent.FromHost(ConnectionId, NetId, PlayerId, 73,
            500, 101, 202, 303, 10, false, DamageKind.Universal, DamageTranslation.Unknown, 120, true, true);
        Check(identity.VictimConnectionId == ConnectionId && identity.AttackerConnectionId == 500 &&
            identity.VictimIdentity.Incarnation == 73 && identity.AttackerIdentity?.Incarnation == 303 &&
            identity.Player.PlayerId == PlayerId && (int)identity.Player.Role.Type == 120 &&
            identity.Player.Role.IsScp && identity.Player.IsGodModeEnabled, "compact damage snapshot preserves all fields");
        var hit = new BeforeDamageEvent(ConnectionId, null, 20, victimRole: (int)RoleTypeId.Scp953,
            victimPlayerId: PlayerId, victimIsScp: true);
        Check(hit.AttackerConnectionId is null && hit.AttackerIdentity is null && !hit.Player.IsGodModeEnabled,
            "compact damage snapshot keeps absent attacker");
        plugin.Events.Player.Hurting(ev =>
        {
            if (ev.Player.Role.IsScp && ev.Player.Role.Type == RoleTypeId.Scp953 && !ev.Player.IsGodModeEnabled)
                ev.Damage *= 0.5;
        }, 10);
        plugin.Events.Player.Hurting(ev => { ev.IsAllowed = false; ev.Damage = double.NaN; }, 5);
        var observed = false;
        plugin.Events.Player.Hurting(ev => { observed = ev.IsAllowed && ev.Damage == 10; ev.IsAllowed = false; });
        plugin.Events.Player.Hurting(ev => ev.IsAllowed = true, -1);
        int before = nativeCalls;
        plugin.DispatchDamageTyped(hit);
        Check(observed && !hit.IsAllowed && hit.Damage == 10 && before == nativeCalls,
            "snapshot-only hurting preserves priority, setter validation, rollback and sticky cancellation");
        var sentinel = BeforeDamageEvent.FromHost(ConnectionId, NetId, PlayerId, 7, null, 0, 0, 0,
            -1, false, DamageKind.Universal, DamageTranslation.Unknown);
        Check(sentinel.IsInstantKill && sentinel.Damage == -1, "unmodified host sentinel");
        Expect<ArgumentOutOfRangeException>(() => sentinel.Damage = -1);
        plugin.ClearEventSubscriptions();
    }
}
