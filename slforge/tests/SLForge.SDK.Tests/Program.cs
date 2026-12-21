using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

// Standalone managed regression harness. The six callbacks model the current ABI 2;
// no game assets, native Rust server, CoreCLR hosting, or external test packages required.
// This does not substitute for the real owner-command / host integration fixture.
internal static unsafe partial class Program
{
    const int ConnectionId = 0; // A legitimate connection ID; default is distinguished by generation.
    const uint NetId = 17;
    const int PlayerId = 42;
    static uint playerGeneration = 1;
    static uint objectGeneration = 2;
    static bool contextReady = true;
    static bool playerPresent = true;
    static bool objectPresent = true;
    static bool healthPresent = true;
    static bool infoExists = true;
    static bool objectVisible = true;
    static int forcedStatus;
    static float health = 80;
    static int nativeCalls;
    static int assertions;

    static int Main()
    {
        if (System.Environment.GetEnvironmentVariable("SLFORGE_NATIVE_BENCH") == "1") return BenchNative();
        if (System.Environment.GetEnvironmentVariable("SLFORGE_DAMAGE_MATRIX") == "1") return DamageMatrix();
        if (System.Environment.GetEnvironmentVariable("SLFORGE_DX_BENCH") == "1")
        {
            BenchPublicApi();
            return 0;
        }
        if (System.Environment.GetEnvironmentVariable("SLFORGE_BENCH") == "1")
        {
            BenchDispatch();
            return 0;
        }
        try
        {
            if (System.Environment.GetEnvironmentVariable("SLFORGE_EVENT_KIND_CONTRACT_ONLY") == "1")
            {
                EventKindSubscriptionContractTests();
                Console.WriteLine($"PASS: {assertions} event-kind contract assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_SUBSCRIBER_DIAGNOSTICS_ONLY") == "1")
            {
                SubscriberDiagnosticsTests();
                Console.WriteLine($"PASS: {assertions} subscriber diagnostics assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_INTEREST_WIRING_ONLY") == "1")
            {
                InterestWiringTests();
                Console.WriteLine($"PASS: {assertions} interest wiring assertions");
                return 0;
            }
            switch (System.Environment.GetEnvironmentVariable("SLFORGE_EVENT_CHANNEL_IDENTITY_ONLY"))
            {
                case "nesting":
                    EventChannelIdentityNestingTest();
                    Console.WriteLine($"PASS: {assertions} event channel nesting assertions");
                    return 0;
                case "drain":
                    EventChannelIdentityDrainTest();
                    Console.WriteLine($"PASS: {assertions} event channel drain assertions");
                    return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_EVENT_CLEANUP_ONLY") == "1")
            {
                EventChannelCleanupTests();
                Console.WriteLine($"PASS: {assertions} event cleanup assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_GROUPED_RELOAD_ONLY") == "1")
            {
                GroupedReloadSubscriptionTests();
                Console.WriteLine($"PASS: {assertions} grouped reload assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_GROUPED_ITEM_USE_ONLY") == "1")
            {
                GroupedItemUseSubscriptionTests();
                Console.WriteLine($"PASS: {assertions} grouped item-use assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_CAPTURE_INFLIGHT_ONLY") == "1")
            {
                StagedCaptureInFlightTests();
                Console.WriteLine($"PASS: {assertions} staged capture in-flight assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_ROOM_ZONE_AND_FOG_ONLY") == "1")
            {
                RoomKnownZoneTests();
                SlForgeGame.SetApi(CreateTable());
                SetGameplayTable();
                ForcedFogReadTests(Player.GetByConnectionId(ConnectionId));
                Console.WriteLine($"PASS: {assertions} room zone and forced fog assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_ROOM_KNOWN_ZONE_ONLY") == "1")
            {
                RoomKnownZoneTests();
                Console.WriteLine($"PASS: {assertions} room known-zone assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_AUDIO_LOG_PLAYBACK_ONLY") == "1")
            {
                AudioLogPlaybackTests();
                Console.WriteLine($"PASS: {assertions} audio log playback assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_PLAYER_VIEW_CAPABILITY_ONLY") == "1")
            {
                PlayerViewCapabilityTests();
                Console.WriteLine($"PASS: {assertions} player view capability assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_LIGHT_CAPABILITY_ONLY") == "1")
            {
                PrivatePointLightCapabilityTests();
                Console.WriteLine($"PASS: {assertions} private point-light capability assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_OWNER_SCHEDULE_ONLY") == "1")
            {
                OwnerScheduleTests();
                Console.WriteLine($"PASS: {assertions} owner schedule assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_SCP049_EVENT_ONLY") == "1")
            {
                Scp049EventTests();
                Console.WriteLine($"PASS: {assertions} SCP-049 outcome assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_FIREARM_ADS_EVENT_ONLY") == "1")
            {
                FirearmAdsEventTests();
                Console.WriteLine($"PASS: {assertions} firearm ADS outcome assertions");
                return 0;
            }
            if (System.Environment.GetEnvironmentVariable("SLFORGE_SCP914_OUTCOME_ONLY") == "1")
            {
                Scp914OutcomeEventTests();
                Console.WriteLine($"PASS: {assertions} SCP-914 outcome assertions");
                return 0;
            }
            TypedOnlyEventContractTests();
            EventChannelCleanupTests();
            SubscriberDiagnosticsTests();
            RoomKnownZoneTests();
            Scp049EventTests();
            FirearmAdsEventTests();
            Scp914OutcomeEventTests();
            Check(sizeof(EntityHandle) == 8, "handle ABI size");
            Check(sizeof(PlayerInfoNative) == 16, "player info ABI size");
            Check(sizeof(GameApiNative) == 7 * IntPtr.Size, "ABI 2 game table size");
            Check(!default(EntityHandle).IsAssigned, "default handle");
            ExpectReason(GameApiUnavailableReason.HostNotConfigured, () => Players.TryGetByConnectionId(0, out _));
            Expect<ArgumentException>(() => SlForgeGame.SetApi(default));
            SlForgeGame.SetApi(CreateTable());
            Expect<ArgumentException>(() => SlForgeGame.SetApi(default)); // do not replace good table
            NativeContractTests();
            LookupAndStats();
            ExtensionTests();
            GameplayTests();
            WorldAndQueueTests();
            AbsenceAndErrors();
            WrongThread();
            GenerationReuse();
            PluginTests();
            CommandsV2Tests();
            AudioLogPlaybackTests();
            OwnerScheduleTests();
            PrivatePointLightCapabilityTests();
            SlForgeGame.Reset();
            Check(!SlForgeGame.HasPlayerApiV1, "extension reset");
            Check(!SlForgeGame.HasGameplayApiV1, "gameplay reset");
            Check(!SlForgeGame.HasWorldApiV1, "world extension reset");
            ExpectReason(GameApiUnavailableReason.HostNotConfigured, () => Players.TryGetByConnectionId(0, out _));
            Console.WriteLine($"PASS: {assertions} managed assertions (simulated ABI 2 + optional player extension)");
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 1;
        }
        finally { SlForgeGame.Reset(); }
    }

    /// <summary>Dispatch micro-benchmark: SLFORGE_BENCH=1 dotnet run -c Release --project this project.
    /// Prints paired (best rep) elapsed and allocated bytes per dispatch for
    /// 0/1/10/100 subscribers, plus a staged BeforeDamage scenario. This
    /// measures the SDK channel only, not PluginManager end-to-end dispatch.</summary>
    static void BenchDispatch()
    {
        var evt = new RoleChangedEvent(ConnectionId, NetId, PlayerId, RoleTypeId.ClassD,
            RoleTypeId.Scientist, RoleSpawnFlags.None, 7);
        foreach (int subscribers in new[] { 0, 1, 10, 100 })
        {
            var plugin = new CountingPlugin();
            long sink = 0;
            var tokens = new List<IDisposable>();
            for (int i = 0; i < subscribers; i++)
                tokens.Add(plugin.Events.RoleChanged(e => { sink += (int)e.NewRole; }, priority: i % 7));
            BenchLoop("BENCH", subscribers, () => plugin.DispatchRoleChangedTyped(evt));
            Console.WriteLine($"BENCH-SINK subscribers={subscribers} sink={sink}");
            foreach (var token in tokens) token.Dispose();
            plugin.ClearEventSubscriptions();
        }

        // Staged dispatch (BeforeDamage): per-handler capture/restore path.
        foreach (int subscribers in new[] { 1, 10 })
        {
            var plugin = new CountingPlugin();
            long sink = 0;
            var tokens = new List<IDisposable>();
            for (int i = 0; i < subscribers; i++)
                tokens.Add(plugin.Events.BeforeDamage(e => { sink += (long)e.Damage; }, priority: i % 7));
            var args = BeforeDamageEvent.FromHost(ConnectionId, NetId, PlayerId, 7, null, 0, 0, 0, 10, false,
                DamageKind.Universal, DamageTranslation.Unknown);
            BenchLoop("BENCH-STAGED", subscribers, () => plugin.DispatchDamageTyped(args));
            Console.WriteLine($"BENCH-SINK staged subscribers={subscribers} sink={sink}");
            foreach (var token in tokens) token.Dispose();
            plugin.ClearEventSubscriptions();
        }
    }

    static void BenchLoop(string label, int subscribers, Action dispatch)
    {
        const int iterations = 100000;
        for (int i = 0; i < 10000; i++) dispatch();
        var stopwatch = new System.Diagnostics.Stopwatch();
        double bestMs = double.MaxValue;
        long bestAllocated = 0;
        for (int rep = 0; rep < 3; rep++)
        {
            GC.Collect();
            long allocatedBefore = GC.GetAllocatedBytesForCurrentThread();
            stopwatch.Restart();
            for (int i = 0; i < iterations; i++) dispatch();
            stopwatch.Stop();
            long allocated = GC.GetAllocatedBytesForCurrentThread() - allocatedBefore;
            if (stopwatch.Elapsed.TotalMilliseconds < bestMs)
            {
                bestMs = stopwatch.Elapsed.TotalMilliseconds;
                bestAllocated = allocated;
            }
        }
        Console.WriteLine(
            $"{label} subscribers={subscribers} iterations={iterations} best_rep " +
            $"elapsed_ms={bestMs:F2} ns_per_event={bestMs * 1_000_000 / iterations:F1} " +
            $"allocated_bytes_per_event={(double)bestAllocated / iterations:F1}");
        // Per-dispatch latency percentiles (includes timer overhead; compare shapes, not absolutes).
        const int samples = 20000;
        var latencies = new long[samples];
        double nsPerTick = 1_000_000_000.0 / System.Diagnostics.Stopwatch.Frequency;
        for (int i = 0; i < samples; i++)
        {
            long start = System.Diagnostics.Stopwatch.GetTimestamp();
            dispatch();
            latencies[i] = (long)((System.Diagnostics.Stopwatch.GetTimestamp() - start) * nsPerTick);
        }
        Array.Sort(latencies);
        long Percentile(double p) => latencies[Math.Min(samples - 1, (int)(samples * p))];
        Console.WriteLine(
            $"{label} subscribers={subscribers} latency_ns " +
            $"p50={Percentile(0.50)} p95={Percentile(0.95)} p99={Percentile(0.99)} max={latencies[^1]}");
    }

    static void PluginTests()
    {
        var counting = new CountingPlugin();
        Check(!counting.HasRoleChangedSubscribers, "no role subscribers initially");
        var order = new List<string>();
        var low = counting.Events.RoleChanged(_ => order.Add("low"), 0);
        var high = counting.Events.RoleChanged(_ => order.Add("high"), 10);
        var mid = counting.Events.RoleChanged(_ => order.Add("mid"), 10);
        Check(counting.HasRoleChangedSubscribers, "role subscribers registered");
        var evt = new RoleChangedEvent(ConnectionId, NetId, PlayerId, RoleTypeId.ClassD, RoleTypeId.Scientist, RoleSpawnFlags.None, 7);
        counting.DispatchRoleChangedTyped(evt);
        Check(string.Join(",", order) == "high,mid,low", "typed subscribers run by priority then registration order");
        high.Dispose();
        order.Clear();
        counting.DispatchRoleChangedTyped(evt);
        Check(string.Join(",", order) == "mid,low", "disposed subscription no longer runs");
        counting.ClearEventSubscriptions();
        Check(!counting.HasRoleChangedSubscribers, "subscriptions cleared on unload");
        order.Clear();
        counting.DispatchRoleChangedTyped(evt);
        Check(order.Count == 0, "cleared subscriptions are not invoked");
        low.Dispose(); mid.Dispose();

        var startPlugin = new CountingPlugin();
        Check(!startPlugin.HasRoundStartedSubscribers, "no round-started subscribers initially");
        var spawnCount = 0;
        var roundSub = startPlugin.Events.RoundStarted(e => spawnCount = e.PlayersSpawned);
        Check(startPlugin.HasRoundStartedSubscribers, "round-started subscription registered");
        startPlugin.DispatchRoundStartedTyped(new RoundStartedEvent(42));
        Check(spawnCount == 42, "round-started typed dispatch carries the spawn count");
        roundSub.Dispose();
        Check(!startPlugin.HasRoundStartedSubscribers, "round-started subscription disposed");

        var commandPlugin = new CountingPlugin();
        var registration = commandPlugin.Commands.Register("hello", ["hi"], ctx =>
            ctx.Args.Count == 0 ? "hello" : $"hello {ctx.Args[0]}");
        var commandContext = new PluginCommandContext("HI", ["world"], CommandSenderKind.ServerConsole, null, 0);
        Check(commandPlugin.TryDispatchCommand(commandContext, out var commandResponse) && commandResponse == "hello world",
            "plugin command dispatch by alias, case-insensitive");
        Check(!commandPlugin.TryDispatchCommand(
            new PluginCommandContext("absent", [], CommandSenderKind.ServerConsole, null, 0), out _),
            "unknown plugin command not handled");
        Expect<InvalidOperationException>(() => commandPlugin.Commands.Register("hi", _ => null));
        Expect<ArgumentException>(() => commandPlugin.Commands.Register("bad name", _ => null));
        Expect<ArgumentException>(() => commandPlugin.Commands.Register("/leading", _ => null));
        registration.Dispose();
        Check(!commandPlugin.TryDispatchCommand(commandContext, out _), "disposed command registration removed");
        var roleOrder = new List<string>();
        var rolePlugin = new CountingPlugin();
        rolePlugin.Events.BeforeRoleChange(e => { roleOrder.Add("low"); e.NewRole = RoleTypeId.ClassD; });
        rolePlugin.Events.BeforeRoleChange(e => roleOrder.Add("high"), priority: 10);
        var roleArgs = new BeforeRoleChangeEvent(0, NetId, PlayerId, 7, RoleTypeId.Spectator, RoleTypeId.Scientist, RoleSpawnFlags.None, "test");
        rolePlugin.DispatchBeforeRoleChangeTyped(roleArgs);
        Check(string.Join(",", roleOrder) == "high,low" && roleArgs.NewRole == RoleTypeId.ClassD, "BeforeRoleChange typed priority and mutation");
        Check(rolePlugin.HasBeforeRoleSubscribers, "BeforeRoleChange interest visible");
        rolePlugin.ClearEventSubscriptions();
        Check(!rolePlugin.HasBeforeRoleSubscribers, "BeforeRoleChange cleared with generation");

        // Staged semantics: a throwing handler's partial mutations (and Cancel)
        // roll back; earlier valid mutations from the same plugin stand.
        var stagedPlugin = new CountingPlugin();
        var stagedSeen = new List<double>();
        stagedPlugin.Events.BeforeDamage(e => e.SetDamage(50));
        stagedPlugin.Events.BeforeDamage(e => { e.SetDamage(999); e.Cancel(); throw new InvalidOperationException("boom"); });
        stagedPlugin.Events.BeforeDamage(e => stagedSeen.Add(e.Damage));
        var stagedArgs = new BeforeDamageEvent(1, 2, 10);
        stagedPlugin.DispatchDamageTyped(stagedArgs);
        Check(stagedSeen.Count == 1 && stagedSeen[0] == 50 && stagedArgs.Damage == 50 && !stagedArgs.IsCancelled,
            "throwing handler mutations and cancel roll back, earlier mutations stand");
        stagedPlugin.Events.BeforeCustomEffectApplied(e => e.SetDurationSeconds(3), 5);
        stagedPlugin.Events.BeforeCustomEffectApplied(e =>
        {
            e.SetIntensity(10);
            e.Cancel();
            throw new InvalidOperationException("rollback");
        });
        var proposed = new BeforeCustomEffectAppliedEvent(1, NetId, PlayerId, 7, "fx:regen", 1, 2, 4);
        stagedPlugin.DispatchBeforeCustomEffectAppliedTyped(proposed);
        Check(proposed.DurationSeconds == 3 && proposed.Intensity == 1 && !proposed.IsCancelled,
            "custom effect throwing handler rolls back its changes and cancellation only");
        foreach (ICancellableEvent decision in new ICancellableEvent[]
        {
            new BeforeDamageEvent(1, null, 10),
            new BeforeRoleChangeEvent(0, NetId, PlayerId, 7, RoleTypeId.Spectator, RoleTypeId.Scientist, RoleSpawnFlags.None, "test"),
            new ConnectionOpeningEvent(5),
            new BeforeCustomEffectAppliedEvent(1, NetId, PlayerId, 7, "fx:regen", 1, 2, 4),
        })
        {
            Check(decision.IsAllowed && !decision.IsCancelled, "common decision starts allowed");
            decision.IsAllowed = false;
            decision.IsAllowed = true;
            Check(!decision.IsAllowed && decision.IsCancelled, "accepted common decision veto is sticky");
        }
        Expect<ArgumentOutOfRangeException>(() => proposed.SetHealPerSecond(float.NaN));
        Expect<ArgumentOutOfRangeException>(() => proposed.SetDurationSeconds(0));
        stagedPlugin.ClearEventSubscriptions();
        Check(!stagedPlugin.HasBeforeCustomEffectAppliedSubscribers, "effect interest cleared");

        // BeforeDamage validation is identical in the constructor and SetDamage.
        Expect<ArgumentOutOfRangeException>(() => new BeforeDamageEvent(1, null, double.NaN));
        Expect<ArgumentOutOfRangeException>(() => new BeforeDamageEvent(1, null, -1));
        Expect<ArgumentOutOfRangeException>(() => new BeforeDamageEvent(1, null, 2_000_000));
        Expect<ArgumentOutOfRangeException>(() => new BeforeDamageEvent(-1, null, 10));
        Expect<ArgumentOutOfRangeException>(() => stagedArgs.SetDamage(double.PositiveInfinity));

        // Host sentinel (-1 instant kill) survives construction and stays cancellable.
        var sentinel = BeforeDamageEvent.FromHost(1, NetId, PlayerId, 7, null, 0, 0, 0, -1, false,
            DamageKind.Universal, DamageTranslation.Unknown);
        Check(sentinel.Damage == -1 && sentinel.VictimIdentity.Incarnation == 7
            && sentinel.VictimConnectionId == 1, "host sentinel damage preserved with victim identity");
        var sentinelPlugin = new CountingPlugin();
        sentinelPlugin.Events.BeforeDamage(e => e.Cancel());
        sentinelPlugin.DispatchDamageTyped(sentinel);
        Check(sentinel.IsCancelled && sentinel.Damage == -1, "sentinel damage cancellable");
        sentinelPlugin.ClearEventSubscriptions();

        // Invalid intermediate staged role mutation rolls back at that handler.
        var rollbackPlugin = new CountingPlugin();
        var seenRole = RoleTypeId.Spectator;
        rollbackPlugin.Events.BeforeRoleChange(e => e.NewRole = (RoleTypeId)500);
        rollbackPlugin.Events.BeforeRoleChange(e => seenRole = e.NewRole, priority: -1);
        var rollbackArgs = new BeforeRoleChangeEvent(0, NetId, PlayerId, 7, RoleTypeId.Spectator, RoleTypeId.Scientist, RoleSpawnFlags.None, "test");
        rollbackPlugin.DispatchBeforeRoleChangeTyped(rollbackArgs);
        Check(seenRole == RoleTypeId.Scientist && rollbackArgs.NewRole == RoleTypeId.Scientist,
            "invalid role mutation rolled back before next handler");
        rollbackPlugin.ClearEventSubscriptions();

        // Connection typed subscriptions: staged cancel rollback per handler,
        // priority order, informational dispatch.
        var connPlugin = new CountingPlugin();
        var connOrder = new List<string>();
        connPlugin.Events.ConnectionOpening(e => { connOrder.Add("low"); e.Cancel(); throw new InvalidOperationException("boom"); });
        connPlugin.Events.ConnectionOpening(e => connOrder.Add($"high:{e.IsCancelled}"), priority: 10);
        var opening = new ConnectionOpeningEvent(5);
        connPlugin.DispatchConnectionOpeningTyped(opening);
        Check(string.Join(",", connOrder) == "high:False,low" && !opening.IsCancelled,
            "connection opening: priority order and cancel-then-throw rollback");
        using var openedToken = connPlugin.Events.ConnectionOpened(e => connOrder.Add($"opened:{e.ConnectionId}"));
        using var closedToken = connPlugin.Events.ConnectionClosed(e => connOrder.Add($"closed:{e.ConnectionId}"));
        connPlugin.DispatchConnectionOpenedTyped(new ConnectionEvent(5));
        Check(connOrder.SequenceEqual(new[] { "high:False", "low", "opened:5" }) &&
            connPlugin.HasConnectionOpenedSubscribers && connPlugin.HasConnectionClosedSubscribers,
            "the opened event does not reach closed subscribers");
        openedToken.Dispose();
        connPlugin.DispatchConnectionClosedTyped(new ConnectionEvent(7));
        Check(connOrder.SequenceEqual(new[] { "high:False", "low", "opened:5", "closed:7" }) &&
            !connPlugin.HasConnectionOpenedSubscribers && connPlugin.HasConnectionClosedSubscribers &&
            connPlugin.HasConnectionOpeningSubscribers, "channels with the same payload keep independent interest and delivery");
        connPlugin.ClearEventSubscriptions();
        Check(!connPlugin.HasConnectionOpeningSubscribers && !connPlugin.HasConnectionOpenedSubscribers &&
            !connPlugin.HasConnectionClosedSubscribers, "all connection subscriptions retire with the generation");
        Expect<ObjectDisposedException>(() => connPlugin.Events.ConnectionOpened(_ => { }));

        // Item events: typed dispatch reaches subscribers in priority order.
        var itemPlugin = new CountingPlugin();
        var itemLog = new List<string>();
        itemPlugin.Events.ItemPickedUp(e => itemLog.Add($"pickup:{e.Serial}:{e.Source}"));
        itemPlugin.Events.ItemDropped(e => itemLog.Add($"dropped:{e.Reason}"), priority: 5);
        itemPlugin.Events.ItemSelected(e => itemLog.Add($"selected:{e.PreviousSerial}->{e.Serial}"));
        itemPlugin.Events.ItemRemoved(e => itemLog.Add($"removed:{e.Cause}"));
        itemPlugin.Events.ItemUse.Started(e => itemLog.Add("use-started"));
        itemPlugin.Events.ItemUse.Completed(e => itemLog.Add("use-completed"));
        itemPlugin.DispatchItemPickedUpTyped(new ItemPickedUpEvent(1, NetId, PlayerId, 7, 42,
            ItemTypeId.Medkit, 99, false, ItemPickupSource.Search));
        itemPlugin.DispatchItemDroppedTyped(new ItemDroppedEvent(1, NetId, PlayerId, 7, 42,
            ItemTypeId.Medkit, 100, ItemDropReason.Thrown));
        itemPlugin.DispatchItemSelectedTyped(new ItemSelectedEvent(1, NetId, PlayerId, 7, 0,
            (ItemTypeId)(-1), 42, ItemTypeId.Medkit));
        itemPlugin.DispatchItemRemovedTyped(new ItemRemovedEvent(1, NetId, PlayerId, 7, 42,
            ItemTypeId.Medkit, ItemRemovalCause.Consumed));
        itemPlugin.DispatchItemUseStartedTyped(new ItemUseStartedEvent(1, NetId, PlayerId, 7, 42, ItemTypeId.Medkit));
        itemPlugin.DispatchItemUseCompletedTyped(new ItemUseCompletedEvent(1, NetId, PlayerId, 7, 42, ItemTypeId.Medkit));
        Check(string.Join(",", itemLog) == "pickup:42:Search,dropped:Thrown,selected:0->42,removed:Consumed,use-started,use-completed",
            "item events typed dispatch");
        Check(itemPlugin.HasItemPickedUpSubscribers && itemPlugin.HasItemUseSubscribers,
            "item interest visible");
        itemPlugin.ClearEventSubscriptions();
        Check(!itemPlugin.HasItemPickedUpSubscribers, "item subscriptions cleared with generation");

        // Firearm events: typed dispatch for shot and attachment changes.
        var gunPlugin = new CountingPlugin();
        var gunLog = new List<string>();
        gunPlugin.Events.ShotFired(e => gunLog.Add($"shot:{e.Serial}:{e.AmmoType}:{e.Bullets}"));
        gunPlugin.Events.AttachmentChanged(e => gunLog.Add($"attach:{e.OldCode}->{e.NewCode}"));
        gunPlugin.Events.Reload.Started(e => gunLog.Add($"reload:{e.Unloading}"));
        gunPlugin.DispatchShotFiredTyped(new ShotFiredEvent(1, NetId, PlayerId, 7, 42,
            ItemTypeId.GunFsp9, ItemTypeId.Ammo9, 1));
        gunPlugin.DispatchAttachmentChangedTyped(new AttachmentChangedEvent(1, NetId, PlayerId, 7, 42,
            ItemTypeId.GunFsp9, 1, 3));
        gunPlugin.DispatchReloadStartedTyped(new ReloadStartedEvent(1, NetId, PlayerId, 7, 42,
            ItemTypeId.GunFsp9, false));
        Check(string.Join(",", gunLog) == "shot:42:Ammo9:1,attach:1->3,reload:False",
            "firearm events typed dispatch");
        gunPlugin.ClearEventSubscriptions();

        // World events: typed dispatch for door/elevator/locker.
        var worldPlugin = new CountingPlugin();
        var worldLog = new List<string>();
        worldPlugin.Events.DoorInteracted(e => worldLog.Add($"door:{e.DoorNetId}:{e.Opened}"));
        worldPlugin.Events.ElevatorUsed(e => worldLog.Add($"elevator:{e.ElevatorNetId}"));
        worldPlugin.Events.LockerToggled(e => worldLog.Add($"locker:{e.Chamber}:{e.Opened}"));
        worldPlugin.DispatchDoorInteractedTyped(new DoorInteractedEvent(1, NetId, PlayerId, 7, 77, 2, true));
        worldPlugin.DispatchElevatorUsedTyped(new ElevatorUsedEvent(1, NetId, PlayerId, 7, 88, 0));
        worldPlugin.DispatchLockerToggledTyped(new LockerToggledEvent(1, NetId, PlayerId, 7, 99, 1, 3, false));
        Check(string.Join(",", worldLog) == "door:77:True,elevator:88,locker:1:False",
            "world events typed dispatch");
        worldPlugin.Events.GeneratorStarted(e => worldLog.Add($"genstarted:{e.GeneratorNetId}"));
        worldPlugin.Events.GeneratorEngaged(e => worldLog.Add($"genengaged:{e.GeneratorNetId}:{e.ActorConnectionId}"));
        worldPlugin.Events.TeslaShocked(e => worldLog.Add($"tesla:{e.TeslaGateNetId}"));
        worldPlugin.DispatchGeneratorStartedTyped(new GeneratorStartedEvent(1, NetId, PlayerId, 7, 55, 1));
        worldPlugin.DispatchGeneratorEngagedTyped(new GeneratorEngagedEvent(55, new PlayerIncarnationIdentity(1, NetId, PlayerId, 7)));
        worldPlugin.DispatchGeneratorEngagedTyped(new GeneratorEngagedEvent(56, null));
        worldPlugin.DispatchTeslaShockedTyped(new TeslaShockedEvent(1, NetId, PlayerId, 7, 66));
        Check(string.Join(",", worldLog) == "door:77:True,elevator:88,locker:1:False,genstarted:55,genengaged:55:1,genengaged:56:,tesla:66",
            "generator and tesla events typed dispatch");
        worldPlugin.ClearEventSubscriptions();
        Check(!worldPlugin.HasGeneratorStartedSubscribers && !worldPlugin.HasGeneratorEngagedSubscribers
            && !worldPlugin.HasTeslaShockedSubscribers, "generator/tesla subscriptions cleared with generation");
        Check(!worldPlugin.HasDoorInteractedSubscribers, "world subscriptions cleared with generation");
        int worldLogCount = worldLog.Count;
        worldPlugin.DispatchGeneratorStartedTyped(new GeneratorStartedEvent(1, NetId, PlayerId, 7, 55, 1));
        worldPlugin.DispatchTeslaShockedTyped(new TeslaShockedEvent(1, NetId, PlayerId, 7, 66));
        Check(worldLog.Count == worldLogCount, "dispatch after clear invokes no new-event handlers");
        Expect<ArgumentOutOfRangeException>(() => new GeneratorStartedEvent(-1, NetId, PlayerId, 7, 55, 1));
        Expect<ArgumentOutOfRangeException>(() => new TeslaShockedEvent(-1, NetId, PlayerId, 7, 66));
        Expect<ArgumentOutOfRangeException>(() => new DecontaminationPhaseChangedEvent(-1, 1.0f));
        Expect<ArgumentOutOfRangeException>(() => new DecontaminationPhaseChangedEvent(0, float.NaN));

        // Round + SCP events: typed dispatch.
        var roundPlugin = new CountingPlugin();
        var roundLog = new List<string>();
        roundPlugin.Events.RoundStarted(e => roundLog.Add($"started:{e.PlayersSpawned}"));
        roundPlugin.Events.RoundEnded(e => roundLog.Add($"ended:{e.Winner}"));
        roundPlugin.Events.WaveSpawned(e => roundLog.Add($"wave:{e.Wave}:{e.Spawned}"));
        roundPlugin.Events.WarheadStarted(e => roundLog.Add($"warhead:{e.Automatic}"));
        roundPlugin.Events.AbilityUsed(e => roundLog.Add($"ability:{e.Role}:{e.AbilityIndex}"));
        roundPlugin.DispatchRoundStartedTyped(new RoundStartedEvent(7));
        roundPlugin.DispatchRoundEndedTyped(new RoundEndedEvent(RoundWinner.ChaosInsurgency));
        roundPlugin.DispatchWaveSpawnedTyped(new WaveSpawnedEvent(WaveKind.Ntf, 5));
        roundPlugin.DispatchWarheadStartedTyped(new WarheadStartedEvent(false));
        roundPlugin.DispatchAbilityUsedTyped(new AbilityUsedEvent(1, NetId, PlayerId, 7, RoleTypeId.Scp106, 3));
        Check(string.Join(",", roundLog) == "started:7,ended:ChaosInsurgency,wave:Ntf:5,warhead:False,ability:Scp106:3",
            "round and ability events typed dispatch");
        float deconElapsed = -1;
        roundPlugin.Events.DecontaminationPhaseChanged(e => { roundLog.Add($"decon:{e.PhaseIndex}"); deconElapsed = e.Elapsed; });
        roundPlugin.DispatchDecontaminationPhaseChangedTyped(new DecontaminationPhaseChangedEvent(2, 61.5f));
        Check(roundLog[^1] == "decon:2" && Math.Abs(deconElapsed - 61.5f) < 0.001f, "decontamination phase event typed dispatch");
        roundPlugin.ClearEventSubscriptions();
        Check(!roundPlugin.HasDecontaminationPhaseChangedSubscribers, "decontamination subscriptions cleared with generation");

        // Group B events: typed dispatch for escape/teleport/toy/landline/pocket/intercom/914/throwable/warhead-cancel.
        var groupBPlugin = new CountingPlugin();
        var groupBLog = new List<string>();
        groupBPlugin.Events.PlayerEscaped(e => groupBLog.Add($"escaped:{e.Scenario}:{e.NewRole}"));
        groupBPlugin.Events.PlayerTeleported(e => groupBLog.Add($"teleported:{e.From.X}->{e.To.Z}"));
        groupBPlugin.Events.AdminToyInteracted(e => groupBLog.Add($"toy:{e.ToyNetId}:{e.Destroyed}:{e.Permitted}"));
        groupBPlugin.Events.LandlineUsed(e => groupBLog.Add($"landline:{e.PhoneNetId}:{e.State}"));
        groupBPlugin.Events.PocketDimensionCaptured(e => groupBLog.Add($"pocketcap:{e.AttackerConnectionId}"));
        groupBPlugin.Events.PocketDimensionEscaped(_ => groupBLog.Add("pocketesc"));
        groupBPlugin.Events.PocketDimensionFailed(_ => groupBLog.Add("pocketfail"));
        groupBPlugin.Events.IntercomUsageStarted(_ => groupBLog.Add("icomstart"));
        groupBPlugin.Events.IntercomUsageEnded(_ => groupBLog.Add("icomend"));
        groupBPlugin.Events.Scp914Activated(e => groupBLog.Add($"s914:{e.Setting}"));
        groupBPlugin.Events.ThrowableThrown(e => groupBLog.Add($"throw:{e.Serial}:{e.ItemType}:{e.ProjectileNetId}:{e.Full}:{e.Cooked}"));
        groupBPlugin.Events.WarheadCancelled(e => groupBLog.Add($"whcancel:{e.ActorConnectionId}"));
        groupBPlugin.DispatchPlayerEscapedTyped(new PlayerEscapedEvent(1, NetId, PlayerId, 7, EscapeScenario.CuffedScientist, RoleTypeId.ChaosConscript));
        groupBPlugin.DispatchPlayerTeleportedTyped(new PlayerTeleportedEvent(1, NetId, PlayerId, 7, new System.Numerics.Vector3(1, 2, 3), new System.Numerics.Vector3(4, 5, 6)));
        groupBPlugin.DispatchAdminToyInteractedTyped(new AdminToyInteractedEvent(1, NetId, PlayerId, 7, 77, 2, true, false));
        groupBPlugin.DispatchLandlineUsedTyped(new LandlineUsedEvent(1, NetId, PlayerId, 7, 88, LandlinePhoneState.InCall));
        groupBPlugin.DispatchPocketDimensionCapturedTyped(new PocketDimensionCapturedEvent(1, NetId, PlayerId, 7, 9, NetId + 1, PlayerId + 1, 8));
        groupBPlugin.DispatchPocketDimensionCapturedTyped(new PocketDimensionCapturedEvent(1, NetId, PlayerId, 7, null));
        groupBPlugin.DispatchPocketDimensionEscapedTyped(new PocketDimensionEscapedEvent(1, NetId, PlayerId, 7));
        groupBPlugin.DispatchPocketDimensionFailedTyped(new PocketDimensionFailedEvent(1, NetId, PlayerId, 7));
        groupBPlugin.DispatchIntercomUsageStartedTyped(new IntercomUsageStartedEvent(1, NetId, PlayerId, 7));
        groupBPlugin.DispatchIntercomUsageEndedTyped(new IntercomUsageEndedEvent());
        groupBPlugin.DispatchScp914ActivatedTyped(new Scp914ActivatedEvent(1, NetId, PlayerId, 7, Scp914Setting.Fine));
        groupBPlugin.DispatchThrowableThrownTyped(new ThrowableThrownEvent(1, NetId, PlayerId, 7, 42, ItemTypeId.GrenadeHe, 99, true, false));
        groupBPlugin.DispatchWarheadCancelledTyped(new WarheadCancelledEvent(new PlayerIncarnationIdentity(1, NetId, PlayerId, 7)));
        groupBPlugin.DispatchWarheadCancelledTyped(new WarheadCancelledEvent(null));
        Check(string.Join(",", groupBLog) == "escaped:CuffedScientist:ChaosConscript,teleported:1->6,toy:77:False:True,landline:88:InCall,pocketcap:9,pocketcap:,pocketesc,pocketfail,icomstart,icomend,s914:Fine,throw:42:GrenadeHe:99:True:False,whcancel:1,whcancel:",
            "group B events typed dispatch");
        groupBPlugin.ClearEventSubscriptions();
        Check(!groupBPlugin.HasPlayerEscapedSubscribers && !groupBPlugin.HasPlayerTeleportedSubscribers
            && !groupBPlugin.HasAdminToyInteractedSubscribers && !groupBPlugin.HasLandlineUsedSubscribers
            && !groupBPlugin.HasPocketDimensionCapturedSubscribers && !groupBPlugin.HasPocketDimensionEscapedSubscribers
            && !groupBPlugin.HasPocketDimensionFailedSubscribers && !groupBPlugin.HasIntercomUsageStartedSubscribers
            && !groupBPlugin.HasIntercomUsageEndedSubscribers && !groupBPlugin.HasScp914ActivatedSubscribers
            && !groupBPlugin.HasThrowableThrownSubscribers && !groupBPlugin.HasWarheadCancelledSubscribers,
            "group B subscriptions cleared with generation");
        Expect<ArgumentOutOfRangeException>(() => new PlayerTeleportedEvent(1, NetId, PlayerId, 7, new System.Numerics.Vector3(float.NaN, 0, 0), new System.Numerics.Vector3(0, 0, 0)));
        Expect<ArgumentOutOfRangeException>(() => new PocketDimensionEscapedEvent(-1, NetId, PlayerId, 7));
        Expect<ArgumentOutOfRangeException>(() => new PlayerEscapedEvent(-1, NetId, PlayerId, 7, EscapeScenario.ClassD, RoleTypeId.ClassD));
        Expect<ArgumentOutOfRangeException>(() => new AdminToyInteractedEvent(-1, NetId, PlayerId, 7, 77, 0, true, false));
        Expect<ArgumentOutOfRangeException>(() => new LandlineUsedEvent(-1, NetId, PlayerId, 7, 88, LandlinePhoneState.Idle));
        Expect<ArgumentOutOfRangeException>(() => new PocketDimensionCapturedEvent(-1, NetId, PlayerId, 7, null));
        Expect<ArgumentOutOfRangeException>(() => new PocketDimensionFailedEvent(-1, NetId, PlayerId, 7));
        Expect<ArgumentOutOfRangeException>(() => new IntercomUsageStartedEvent(-1, NetId, PlayerId, 7));
        Expect<ArgumentOutOfRangeException>(() => new Scp914ActivatedEvent(-1, NetId, PlayerId, 7, Scp914Setting.Rough));
        Expect<ArgumentOutOfRangeException>(() => new ThrowableThrownEvent(-1, NetId, PlayerId, 7, 42, ItemTypeId.GrenadeHe, 99, true, false));
        Expect<ArgumentOutOfRangeException>(() => new PlayerTeleportedEvent(1, NetId, PlayerId, 7, new System.Numerics.Vector3(0, 0, 0), new System.Numerics.Vector3(0, float.PositiveInfinity, 0)));
        Expect<ArgumentOutOfRangeException>(() => new WarheadCancelledEvent(new PlayerIncarnationIdentity(-1, NetId, PlayerId, 7)));

        // Group C events: typed dispatch for handcuffs/cassie/spectating/radio/lever/generator transitions.
        var groupCPlugin = new CountingPlugin();
        var groupCLog = new List<string>();
        groupCPlugin.Events.PlayerHandcuffed(e => groupCLog.Add($"cuffed:{e.AttackerConnectionId}"));
        groupCPlugin.Events.PlayerHandcuffsRemoved(_ => groupCLog.Add("uncuffed"));
        groupCPlugin.Events.CassieAnnouncementQueued(e => groupCLog.Add($"cassie:{e.Content}:{e.SubtitleMode}:{e.Background}"));
        groupCPlugin.Events.SpectatingTargetChanged(e => groupCLog.Add($"spec:{e.PreviousTargetNetId}->{e.NewTargetNetId}"));
        groupCPlugin.Events.RadioToggled(e => groupCLog.Add($"radio:{e.Serial}:{e.Enabled}:{e.Range}"));
        groupCPlugin.Events.WarheadLeverToggled(e => groupCLog.Add($"lever:{e.PanelNetId}:{e.Enabled}"));
        groupCPlugin.Events.GeneratorUnlocked(e => groupCLog.Add($"genunlock:{e.GeneratorNetId}"));
        groupCPlugin.Events.GeneratorDoorToggled(e => groupCLog.Add($"gendoor:{e.Opened}"));
        groupCPlugin.Events.GeneratorActivationStopped(e => groupCLog.Add($"genstop:{e.ViaCancelButton}"));
        groupCPlugin.DispatchPlayerHandcuffedTyped(new PlayerHandcuffedEvent(2, NetId + 5, PlayerId + 2, 7, 1, NetId, PlayerId, 7));
        groupCPlugin.DispatchPlayerHandcuffsRemovedTyped(new PlayerHandcuffsRemovedEvent(2, NetId + 5, PlayerId + 2, 7, HandcuffsRemovedCause.CustodyLapsed));
        groupCPlugin.DispatchCassieAnnouncementQueuedTyped(new CassieAnnouncementQueuedEvent("HELLO", true, CassieSubtitleMode.Automatic, -1.0f));
        groupCPlugin.DispatchSpectatingTargetChangedTyped(new SpectatingTargetChangedEvent(1, NetId, PlayerId, 7, 0, NetId + 9, new PlayerIncarnationIdentity(3, NetId + 9, PlayerId + 3, 7), null));
        groupCPlugin.DispatchRadioToggledTyped(new RadioToggledEvent(1, NetId, PlayerId, 7, 42, false, RadioRange.Long));
        groupCPlugin.DispatchWarheadLeverToggledTyped(new WarheadLeverToggledEvent(1, NetId, PlayerId, 7, 55, true));
        groupCPlugin.DispatchGeneratorUnlockedTyped(new GeneratorUnlockedEvent(1, NetId, PlayerId, 7, 66));
        groupCPlugin.DispatchGeneratorDoorToggledTyped(new GeneratorDoorToggledEvent(1, NetId, PlayerId, 7, 66, true));
        groupCPlugin.DispatchGeneratorActivationStoppedTyped(new GeneratorActivationStoppedEvent(1, NetId, PlayerId, 7, 66, true));
        Check(string.Join(",", groupCLog) == "cuffed:1,uncuffed,cassie:HELLO:Automatic:True,spec:0->26,radio:42:False:Long,lever:55:True,genunlock:66,gendoor:True,genstop:True",
            "group C events typed dispatch");
        groupCPlugin.ClearEventSubscriptions();
        Check(!groupCPlugin.HasPlayerHandcuffedSubscribers && !groupCPlugin.HasPlayerHandcuffsRemovedSubscribers
            && !groupCPlugin.HasCassieAnnouncementQueuedSubscribers && !groupCPlugin.HasSpectatingTargetChangedSubscribers
            && !groupCPlugin.HasRadioToggledSubscribers && !groupCPlugin.HasWarheadLeverToggledSubscribers
            && !groupCPlugin.HasGeneratorUnlockedSubscribers && !groupCPlugin.HasGeneratorDoorToggledSubscribers
            && !groupCPlugin.HasGeneratorActivationStoppedSubscribers,
            "group C subscriptions cleared with generation");
        EventKindSubscriptionContractTests();

        // Group E events: typed dispatch for voice/mute/restart/knob/grenade.
        var groupEPlugin = new CountingPlugin();
        var groupELog = new List<string>();
        groupEPlugin.Events.VoiceChannelChanged(e => groupELog.Add($"voice:{e.Channel}"));
        groupEPlugin.Events.MuteFlagsChanged(e => groupELog.Add($"mute:{e.Flags}"));
        groupEPlugin.Events.RoundRestartRequested(e => groupELog.Add($"restartreq:{e.Automatic}"));
        groupEPlugin.Events.RoundRestarted(_ => groupELog.Add("restarted"));
        groupEPlugin.Events.Scp914KnobChanged(e => groupELog.Add($"knob:{e.Previous}->{e.Current}"));
        groupEPlugin.Events.GrenadeExploded(e => groupELog.Add($"boom:{e.Position.X}:{e.AttackerConnectionId}"));
        groupEPlugin.DispatchVoiceChannelChangedTyped(new VoiceChannelChangedEvent(1, NetId, PlayerId, 7, VoiceChannel.Intercom));
        groupEPlugin.DispatchMuteFlagsChangedTyped(new MuteFlagsChangedEvent(1, NetId, PlayerId, 7, VoiceMuteFlags.GlobalRegular));
        groupEPlugin.DispatchRoundRestartRequestedTyped(new RoundRestartRequestedEvent(true));
        groupEPlugin.DispatchRoundRestartedTyped(new RoundRestartedEvent());
        groupEPlugin.DispatchScp914KnobChangedTyped(new Scp914KnobChangedEvent(1, NetId, PlayerId, 7, Scp914Setting.Coarse, Scp914Setting.Fine));
        groupEPlugin.DispatchGrenadeExplodedTyped(new GrenadeExplodedEvent(new PlayerIncarnationIdentity(1, NetId, PlayerId, 7), new System.Numerics.Vector3(1, 2, 3)));
        groupEPlugin.DispatchGrenadeExplodedTyped(new GrenadeExplodedEvent(null, new System.Numerics.Vector3(4, 5, 6)));
        Check(string.Join(",", groupELog) == "voice:Intercom,mute:GlobalRegular,restartreq:True,restarted,knob:Coarse->Fine,boom:1:1,boom:4:",
            "group E events typed dispatch");
        groupEPlugin.ClearEventSubscriptions();
        Check(!groupEPlugin.HasVoiceChannelChangedSubscribers && !groupEPlugin.HasMuteFlagsChangedSubscribers
            && !groupEPlugin.HasRoundRestartRequestedSubscribers && !groupEPlugin.HasRoundRestartedSubscribers
            && !groupEPlugin.HasScp914KnobChangedSubscribers && !groupEPlugin.HasGrenadeExplodedSubscribers,
            "group E subscriptions cleared with generation");
        Expect<ArgumentOutOfRangeException>(() => new GrenadeExplodedEvent(null, new System.Numerics.Vector3(float.NaN, 0, 0)));
        Expect<ArgumentOutOfRangeException>(() => new GrenadeExplodedEvent(null, new System.Numerics.Vector3(0, float.PositiveInfinity, 0)));
        Expect<ArgumentOutOfRangeException>(() => new GrenadeExplodedEvent(null, new System.Numerics.Vector3(0, 0, float.NaN)));
        Expect<ArgumentOutOfRangeException>(() => new VoiceChannelChangedEvent(-1, NetId, PlayerId, 7, VoiceChannel.Radio));
        Expect<ArgumentOutOfRangeException>(() => new MuteFlagsChangedEvent(-1, NetId, PlayerId, 7, VoiceMuteFlags.LocalRegular));
        Expect<ArgumentOutOfRangeException>(() => new Scp914KnobChangedEvent(-1, NetId, PlayerId, 7, Scp914Setting.Rough, Scp914Setting.Fine));

        // Group G events: typed dispatch for jailbird/914-cycle/warhead-unlock/voice-start.
        var groupGPlugin = new CountingPlugin();
        var groupGLog = new List<string>();
        groupGPlugin.Events.JailbirdAttacked(e => groupGLog.Add($"jbhit:{e.Serial}:{e.Charged}:{e.HitPlayer}:{e.Damage}"));
        groupGPlugin.Events.JailbirdExploded(e => groupGLog.Add($"jbboom:{e.Serial}"));
        groupGPlugin.Events.Scp914CycleCompleted(e => groupGLog.Add($"914done:{e.Setting}:{e.Mode}:{e.ActorConnectionId}"));
        groupGPlugin.Events.WarheadPanelUnlocked(e => groupGLog.Add($"whunlock:{e.PanelNetId}"));
        groupGPlugin.Events.VoiceStartedTransmitting(_ => groupGLog.Add("voicestart"));
        groupGPlugin.DispatchJailbirdAttackedTyped(new JailbirdAttackedEvent(1, NetId, PlayerId, 7, 42, true, true, 35f));
        groupGPlugin.DispatchJailbirdExplodedTyped(new JailbirdExplodedEvent(1, NetId, PlayerId, 7, 43));
        groupGPlugin.DispatchScp914CycleCompletedTyped(new Scp914CycleCompletedEvent(new PlayerIncarnationIdentity(1, NetId, PlayerId, 7), Scp914Setting.Fine, 2));
        groupGPlugin.DispatchScp914CycleCompletedTyped(new Scp914CycleCompletedEvent(null, Scp914Setting.Rough, 1));
        groupGPlugin.DispatchWarheadPanelUnlockedTyped(new WarheadPanelUnlockedEvent(1, NetId, PlayerId, 7, 55));
        groupGPlugin.DispatchVoiceStartedTransmittingTyped(new VoiceStartedTransmittingEvent(1, NetId, PlayerId, 7));
        Check(string.Join(",", groupGLog) == "jbhit:42:True:True:35,jbboom:43,914done:Fine:2:1,914done:Rough:1:,whunlock:55,voicestart",
            "group G events typed dispatch");
        groupGPlugin.ClearEventSubscriptions();
        Check(!groupGPlugin.HasJailbirdAttackedSubscribers && !groupGPlugin.HasJailbirdExplodedSubscribers
            && !groupGPlugin.HasScp914CycleCompletedSubscribers && !groupGPlugin.HasWarheadPanelUnlockedSubscribers
            && !groupGPlugin.HasVoiceStartedTransmittingSubscribers,
            "group G subscriptions cleared with generation");
        Expect<ArgumentOutOfRangeException>(() => new JailbirdAttackedEvent(1, NetId, PlayerId, 7, 42, false, false, -1f));
        Expect<ArgumentOutOfRangeException>(() => new JailbirdAttackedEvent(-1, NetId, PlayerId, 7, 42, false, false, 0f));
        Expect<ArgumentOutOfRangeException>(() => new JailbirdAttackedEvent(1, NetId, PlayerId, 7, 42, false, false, float.NaN));
        Expect<ArgumentOutOfRangeException>(() => new JailbirdAttackedEvent(1, NetId, PlayerId, 7, 42, false, false, float.PositiveInfinity));
        Expect<ArgumentOutOfRangeException>(() => new Scp914CycleCompletedEvent(null, Scp914Setting.Fine, 8));
        Expect<ArgumentOutOfRangeException>(() => new Scp914CycleCompletedEvent(null, Scp914Setting.Fine, -1));
        Expect<ArgumentOutOfRangeException>(() => new Scp914CycleCompletedEvent(null, (Scp914Setting)5, 1));
        Expect<ArgumentOutOfRangeException>(() => new JailbirdExplodedEvent(-1, NetId, PlayerId, 7, 42));
        Expect<ArgumentOutOfRangeException>(() => new WarheadPanelUnlockedEvent(-1, NetId, PlayerId, 7, 55));
        Expect<ArgumentOutOfRangeException>(() => new VoiceStartedTransmittingEvent(-1, NetId, PlayerId, 7));

        // Group H events: typed dispatch for dry-fire and Micro-HID lifecycle.
        var groupHPlugin = new CountingPlugin();
        var groupHLog = new List<string>();
        groupHPlugin.Events.DryFired(e => groupHLog.Add($"dry:{e.Serial}:{e.ItemType}"));
        groupHPlugin.Events.MicroHidExploded(e => groupHLog.Add($"hidboom:{e.Serial}"));
        groupHPlugin.Events.MicroHidWindDown(e => groupHLog.Add($"hidwind:{e.Readiness.ToString(System.Globalization.CultureInfo.InvariantCulture)}"));
        groupHPlugin.DispatchDryFiredTyped(new DryFiredEvent(1, NetId, PlayerId, 7, 42, ItemTypeId.GunFsp9));
        groupHPlugin.DispatchMicroHidExplodedTyped(new MicroHidExplodedEvent(1, NetId, PlayerId, 7, 43));
        groupHPlugin.DispatchMicroHidWindDownTyped(new MicroHidWindDownEvent(1, NetId, PlayerId, 7, 43, 0.5f));
        Check(string.Join(",", groupHLog) == "dry:42:GunFsp9,hidboom:43,hidwind:0.5",
            "group H events typed dispatch");
        groupHPlugin.ClearEventSubscriptions();
        Check(!groupHPlugin.HasDryFiredSubscribers && !groupHPlugin.HasMicroHidExplodedSubscribers
            && !groupHPlugin.HasMicroHidWindDownSubscribers,
            "group H subscriptions cleared with generation");
        Expect<ArgumentOutOfRangeException>(() => new DryFiredEvent(-1, NetId, PlayerId, 7, 42, ItemTypeId.GunFsp9));
        Expect<ArgumentOutOfRangeException>(() => new MicroHidExplodedEvent(-1, NetId, PlayerId, 7, 43));
        Expect<ArgumentOutOfRangeException>(() => new MicroHidWindDownEvent(1, NetId, PlayerId, 7, 43, 1.5f));
        Expect<ArgumentOutOfRangeException>(() => new MicroHidWindDownEvent(1, NetId, PlayerId, 7, 43, float.NaN));
        Expect<ArgumentOutOfRangeException>(() => new CassieAnnouncementQueuedEvent("X", true, CassieSubtitleMode.None, float.NaN));
        Check((int)EventKind.PlayerHandcuffed == 51 && (int)EventKind.GeneratorActivationStopped == 59
            && (int)EventKind.RoleChanged == 1 && (int)EventKind.WarheadCancelled == 50
            && (int)EventKind.VoiceChannelChanged == 60 && (int)EventKind.GrenadeExploded == 65
            && (int)EventKind.JailbirdAttacked == 66 && (int)EventKind.VoiceStartedTransmitting == 70
            && (int)EventKind.DryFired == 71 && (int)EventKind.MicroHidWindDown == 73
            && (int)EventKind.BeforeCustomEffectApplied == 74 && (int)EventKind.CustomEffectApplied == 75
            && (int)EventKind.CustomEffectRemoved == 76 && (int)EventKind.CustomEffectTicked == 77,
            "event kind stable ids");

        // Dispose during dispatch: the disposed handler never starts.
        var disposePlugin = new CountingPlugin();
        var disposeLog = new List<string>();
        IDisposable? secondToken = null;
        disposePlugin.Events.RoleChanged(_ => { disposeLog.Add("first"); secondToken!.Dispose(); });
        secondToken = disposePlugin.Events.RoleChanged(_ => disposeLog.Add("second"));
        var disposeEvent = new RoleChangedEvent(ConnectionId, NetId, PlayerId, RoleTypeId.ClassD, RoleTypeId.Scientist, RoleSpawnFlags.None, 7);
        disposePlugin.DispatchRoleChangedTyped(disposeEvent);
        Check(string.Join(",", disposeLog) == "first", "dispose during dispatch suppresses later handler");

        // Clear during dispatch (generation unload): remaining handlers never run.
        var clearPlugin = new CountingPlugin();
        var clearLog = new List<string>();
        clearPlugin.Events.RoleChanged(_ => { clearLog.Add("first"); clearPlugin.ClearEventSubscriptions(); });
        clearPlugin.Events.RoleChanged(_ => clearLog.Add("second"), priority: -1);
        clearPlugin.DispatchRoleChangedTyped(disposeEvent);
        Check(string.Join(",", clearLog) == "first", "clear during dispatch suppresses later handlers");
        Expect<ObjectDisposedException>(() => clearPlugin.Events.RoleChanged(_ => { }));

        // Subscribe during dispatch takes effect from the next dispatch only.
        var latePlugin = new CountingPlugin();
        var lateLog = new List<string>();
        latePlugin.Events.RoleChanged(_ =>
        {
            lateLog.Add("first");
            latePlugin.Events.RoleChanged(_2 => lateLog.Add("late"), priority: 100);
        });
        latePlugin.DispatchRoleChangedTyped(disposeEvent);
        Check(string.Join(",", lateLog) == "first", "late subscription not called in current dispatch");
        latePlugin.DispatchRoleChangedTyped(disposeEvent);
        Check(lateLog.Contains("late"), "late subscription called in next dispatch");
        latePlugin.ClearEventSubscriptions();

        // Concurrent subscribe/dispose while dispatching on another thread.
        var concurrentPlugin = new CountingPlugin();
        concurrentPlugin.Events.PlayerAdded(_ => { });
        using var stop = new CancellationTokenSource();
        var workers = Enumerable.Range(0, 4).Select(_ => Task.Run(() =>
        {
            while (!stop.IsCancellationRequested)
            {
                var token = concurrentPlugin.Events.PlayerAdded(_ => { });
                token.Dispose();
            }
        })).ToArray();
        var playerEvent = new PlayerEvent(ConnectionId, NetId, PlayerId, 7);
        for (int i = 0; i < 2000; i++) concurrentPlugin.DispatchPlayerTyped(1, playerEvent);
        stop.Cancel();
        Task.WaitAll(workers);
        Check(true, "concurrent subscribe/dispose during dispatch does not fault");
        concurrentPlugin.ClearEventSubscriptions();


        var permPlugin = new CountingPlugin();
        permPlugin.Commands.Register("kickme", _ => "kicked", "KickingAndShortTermBanning");
        Check(permPlugin.TryGetCommandPermission("kickme", out var required) && required == "KickingAndShortTermBanning",
            "permission query returns required permission without invoking handler");
        Check(!permPlugin.TryGetCommandPermission("absent", out var none) && none is null,
            "permission query for unclaimed name");
        Expect<ArgumentException>(() => permPlugin.Commands.Register("badperm", _ => null, "has space"));
        commandPlugin.Commands.Register("boom", _ => throw new InvalidOperationException("handler failed"));
        Check(commandPlugin.TryDispatchCommand(
            new PluginCommandContext("boom", [], CommandSenderKind.Query, null, 0), out var failure) && failure!.Contains("failed"),
            "throwing command handler is claimed with failure response");
        commandPlugin.ClearCommandRegistrations();
        Check(!commandPlugin.TryDispatchCommand(
            new PluginCommandContext("boom", [], CommandSenderKind.Query, null, 0), out _),
            "command registrations cleared on unload");

        var directory = Path.Combine(Path.GetTempPath(), "slforge-sdk-tests-" + Guid.NewGuid().ToString("N"));
        try
        {
            // Generation-tagged service subscriptions die with their tag, token drops included.
        var tag = new object();
        SlForgeNative.SubscriptionTag = tag;
        var visual = new PrivateVisualNative { WorldId = 2, NetId = 3, RecipientNetId = 4 };
        PluginObjectTracker.TrackPrivateVisual(new EntityHandle(4, 1), visual);
        Check(PluginObjectTracker.CountForTests == 1, "private visual tracked");
        PluginObjectTracker.TrackPrivateVisual(new EntityHandle(5, 1), new PrivateVisualNative { WorldId = 2, NetId = 6, RecipientNetId = 5 });
        PluginObjectTracker.ForgetRecipient(5);
        Check(PluginObjectTracker.CountForTests == 1, "leaving removes only its private visuals");
        PluginObjectTracker.UntrackPrivateVisual(visual);
        Check(PluginObjectTracker.CountForTests == 0, "destroyed visual removed before generation unload");
        _ = SlForgeNative.Subscribe("svc", 1, "evt", _ => { });
        SlForgeNative.SubscriptionTag = null;
        Check(SlForgeNative.HandlerCount == 1, "tagged service handler registered");
        SlForgeNative.RemoveHandlersTagged(tag);
        Check(SlForgeNative.HandlerCount == 0, "tagged service handlers removed with generation");
        SlForgeNative.SubscriptionTag = tag;
        _ = SlForgeNative.Subscribe("svc", 1, "evt", _ => { });
        SlForgeNative.SubscriptionTag = null;
        Check(SlForgeNative.HandlerCount == 0, "retired tag cannot resurrect native handlers");

        var duringDispatch = new object();
        var retiredDeliveries = 0;
        var disposedDeliveries = 0;
        IDisposable? disposed = null;
        using (SlForgeNative.Subscribe("svc", 1, "evt", _ =>
        {
            SlForgeNative.RemoveHandlersTagged(duringDispatch);
            disposed!.Dispose();
        }))
        {
            SlForgeNative.SubscriptionTag = duringDispatch;
            using var retired = SlForgeNative.Subscribe("svc", 1, "evt", _ => retiredDeliveries++);
            SlForgeNative.SubscriptionTag = null;
            using (disposed = SlForgeNative.Subscribe("svc", 1, "evt", _ => disposedDeliveries++))
            {
                var events = new AbiWriter();
                events.UInt32(1);
                events.String("svc");
                events.UInt32(1);
                events.String("evt");
                events.UInt32(0);
                SlForgeNative.DispatchEvents(events.ToArray());
            }
        }
        Check(retiredDeliveries == 0, "generation retired during drain cannot receive a copied event callback");
        Check(disposedDeliveries == 0, "subscription disposed during drain cannot receive a copied event callback");

        // Lifetime token + periodic scheduling bound to the plugin generation.
        var schedulerPlugin = new CountingPlugin();
        Check(!schedulerPlugin.LifetimeToken.IsCancellationRequested, "lifetime token starts live");
        int ticks = 0;
        using var handle = schedulerPlugin.StartPeriodic(() => ticks++);
        var deadline = DateTime.UtcNow + TimeSpan.FromSeconds(3);
        while (ticks < 2 && DateTime.UtcNow < deadline)
        {
            schedulerPlugin.OwnerWork.DrainOne(out _);
            Thread.Yield();
        }
        Check(ticks >= 2, "RunEvery fires repeatedly");
        handle.Dispose();
        schedulerPlugin.LifetimeToken.Register(() => throw new InvalidOperationException("expected cancellation failure"));
        schedulerPlugin.CancelLifetime();
        Check(schedulerPlugin.LifetimeToken.IsCancellationRequested, "lifetime token cancels on unload");

        var configPlugin = new ConfigPlugin { ConfigurationDirectory = directory };
            configPlugin.OnEnabled();
            Check(configPlugin.EnabledHook && configPlugin.Config.Value == 3, "Plugin<TConfig> loads defaults");
            Check(File.Exists(Path.Combine(directory, "settings.json")), "Plugin<TConfig> creates settings file");
            configPlugin.Config.Value = 9;
            configPlugin.SaveConfig();
            var reloaded = new ConfigPlugin { ConfigurationDirectory = directory };
            reloaded.OnEnabled();
            Check(reloaded.Config.Value == 9, "Plugin<TConfig> reloads saved config");
            Check(configPlugin.Name.Length > 0 && configPlugin.Version.ToString().Length > 0, "plugin metadata defaults");
        }
        finally
        {
            try { Directory.Delete(directory, true); } catch { }
        }
    }

    static void WorldAndQueueTests()
    {
        Check(sizeof(WorldApiNative)==15*IntPtr.Size,"world extension table size");
        Check(sizeof(PoseNative)==40 && sizeof(PrimitiveNative)==64 && sizeof(PrivateVisualNative)==16,"world ABI payload sizes");
        Check(!SlForgeGame.HasWorldApiV1,"old host lacks world extension");
        Expect<ArgumentException>(()=>SlForgeGame.SetWorldApi(default));
        var queue=new OwnerQueue();
        int called=0;
        var task=queue.Enqueue(()=>called++,default);
        Check(queue.HasPending && called==0 && !task.IsCompleted,"queue deferred");
        Check(queue.DrainOne() && called==1 && task.IsCompletedSuccessfully,"queue owner execution");
        using var cts=new CancellationTokenSource();
        var canceled=queue.Enqueue(()=>called++,cts.Token);
        cts.Cancel();
        Check(!queue.DrainOne() && canceled.IsCanceled && called==1,"canceled task discarded without consuming drain budget");
        var pending=Enumerable.Range(0,64).Select(_=>queue.Enqueue(()=>called++,default)).ToArray();
        Check(queue.Enqueue(()=>called++,default).IsFaulted,"bounded queue");
        queue.Stop();
        Check(pending.All(t=>t.IsCanceled) && !queue.HasPending && !queue.DrainOne(),"stop retires queued work");
        Check(queue.Enqueue(()=>called++,default).IsCanceled && called==1,"retired queue cannot execute");
    }

    static float maxHealth = 100;
    static bool teleportSupported = true;
    static System.Numerics.Vector3 position = new(1, 2, 3);
    static bool growListOnce;
    static bool invalidListCount;

    static PlayerApiNative PlayerTable() => new()
    {
        List = &ListHandles, State = &State, Nickname = &Nickname,
        Inventory = &Inventory, Ammo = &Ammo, SetMaxHealth = &SetMaxHealth, Teleport = &Teleport,
    };

    static void ExtensionTests()
    {
        Check(sizeof(PlayerApiNative) == 7 * IntPtr.Size, "extension table layout");
        Check(sizeof(PlayerStateNative) == 56, "player state layout");
        Check(SlForgeGame.AbiRecordCount == 19 && SlForgeGame.AbiFieldCount == 97,
            "generated ABI contract counts");
        Check(SlForgeGame.AbiFingerprint.StartsWith("fnv1a64:") && SlForgeGame.AbiManifest.Contains("table GameplayApiV1"),
            "generated ABI fingerprint and manifest");
        Check(sizeof(InventoryEntry) == 8 && sizeof(AmmoEntry) == 8, "entry layout");
        Check(!SlForgeGame.HasPlayerApiV1, "old host has no extension");
        Expect<NotSupportedException>(() => _ = Players.List);
        Expect<ArgumentException>(() => SlForgeGame.SetPlayerApi(default));
        SlForgeGame.SetPlayerApi(PlayerTable());
        Check(SlForgeGame.HasPlayerApiV1, "extension negotiated");
        Expect<ArgumentException>(() => SlForgeGame.SetPlayerApi(default));
        var player = Player.GetByConnectionId(ConnectionId);
        Check(Players.List.Count == 1 && Players.List[0] == player, "list uses real generation");
        Check(Players.TryGetByPlayerId(PlayerId, out var byId) && byId == player, "RA ID lookup");
        Check(Players.TryGetByNetId(NetId, out var byNet) && byNet == player, "net ID lookup");
        Check(!Players.TryGetByPlayerId(999, out _), "missing player ID");
        Check(player.Nickname == "Тест" && Players.FindByNickname("Тест").Single() == player, "UTF-8 nickname");
        var old = player.ReadState();
        Check(old.Role.Type == RoleTypeId.Scp953 && old.Role.Team == TeamId.Scps && old.Role.IsAlive,
            "15.0 role and team");
        Check(!old.Role.IsSpectator && Players.WhereRole(role => role.IsAlive && role.IsScp).Single() == player,
            "role snapshot filter");
        Check(old.Health == health && old.MaxHealth == maxHealth && old.CurrentItemSerial == 17 && old.Incarnation == 7, "state fields");
        Check(player.Incarnation == 7 && player.TryReadIncarnation(out var incarnation) && incarnation == 7, "player incarnation");
        var roleEvent = new RoleChangedEvent(ConnectionId, NetId, PlayerId, RoleTypeId.ClassD, RoleTypeId.Scientist, RoleSpawnFlags.All, 7);
        Check(roleEvent.TryGetPlayer(out var eventPlayer) && eventPlayer == player && eventPlayer.Handle == player.Handle, "role event resolves same incarnation");
        var staleEvent = new RoleChangedEvent(ConnectionId, NetId, PlayerId, RoleTypeId.ClassD, RoleTypeId.Scientist, RoleSpawnFlags.All, 8);
        Check(!staleEvent.TryGetPlayer(out _), "role event rejects reused connection incarnation");
        Expect<GameEntityUnavailableException>(() => staleEvent.GetPlayer());
        Check(PlayerIncarnationIdentity.TryCapture(player, out var captured)
            && captured.Incarnation == 7 && captured.TryResolve(out var resolved) && resolved == player
            && roleEvent.IncarnationIdentity == captured, "incarnation identity captures and resolves");
        Check(!new PlayerIncarnationIdentity(ConnectionId, NetId, PlayerId, 999).TryResolve(out _),
            "incarnation identity rejects mismatched generation");
        var diedEvent = new PlayerDiedEvent(ConnectionId, NetId, PlayerId, 7, ConnectionId,
            DamageKind.Universal, DamageTranslation.Unknown, 25, NetId, PlayerId, 7);
        Check(diedEvent.AttackerIdentity is { } attackerIdentity && attackerIdentity.TryResolve(out var attackerPlayer)
            && attackerPlayer == player && diedEvent.TryGetAttacker(out var attackerAgain) && attackerAgain == player,
            "death event attacker identity resolves");
        Check(player.Inventory.TryGetItem(17, out var item) && item.Type == (ItemTypeId)6 && item.Serial == 17 && item.Owner == player, "serial lookup");
        Check(player.TryReadLoadout(out var loadout) && loadout.Inventory.Count == 2 &&
            loadout.CurrentItem is { Serial: 17 } && loadout.Inventory.TryGetByCategory(ItemCategory.Keycard, out var slot) &&
            slot.Item == item && loadout.Inventory.CountOf(item.Type) == 1, "copied loadout and stock categories");
        Check(item.Exists && item.IsCurrent && item.ReadSnapshot().ItemTypeId == 6, "item facade reads");
        Check(player.Inventory.GetItem(18).Type == (ItemTypeId)7, "item by serial");
        Check(player.Inventory.Items[0] == item, "inventory items are item facades");
        Check(player.Inventory.CurrentItem == item && player.Inventory.TryGetCurrentItem(out var current) && current == item, "current item");
        Check(player.Items.Count == 2 && player.CurrentItem == item, "player item shortcuts");
        Check(Players.TryFind("42", out var foundById) && foundById == player, "TryFind by player id");
        Check(Players.TryFind(player.Nickname, out var foundByName) && foundByName == player, "TryFind by nickname");
        Check(!Players.TryFind("nobody", out _), "TryFind unknown");
        Check(player.Position == new System.Numerics.Vector3(1, 2, 3) && player.Yaw == 90, "position and yaw aliases");
        Check(player.TryReadState(out var stateNow) && stateNow.Incarnation == 7, "TryReadState");
        var joined = new PlayerEvent(ConnectionId, NetId, PlayerId, 7);
        Check(joined.TryGetPlayer(out var joinedPlayer) && joinedPlayer == player, "PlayerEvent resolves same incarnation");
        Check(!new PlayerEvent(ConnectionId, NetId, PlayerId, 99).TryGetPlayer(out _), "PlayerEvent rejects reused connection");
        Check(Players.Count == 1 && Players.Get(RoleTypeId.Scp953).Count == 1 && Players.Get(TeamId.ChaosInsurgency).Count == 0, "players by role and team");
        Check(player.Role == RoleTypeId.Scp953 && RoleTypeId.Scp953 == player.Role , "role comparison operators");
        Check(player.Inventory.Items.Count == 2 && player.Inventory.HasItem(6), "inventory list");
        Check(player.Inventory.Ammo.Single().Amount == 45, "reserve ammo");
        player.SetMaxHealth(40);
        Check(player.MaxHealth == 40 && player.Health == 40 && old.MaxHealth == 100, "max health clamp and immutable snapshot");
        Expect<ArgumentOutOfRangeException>(() => player.SetMaxHealth(float.NaN));
        player.Teleport(new(3, 5, 7));
        Check(player.Movement.StoredPosition == new System.Numerics.Vector3(3, 5, 7), "teleport delegates");
        teleportSupported = false;
        Check(!player.Movement.TryTeleport(new(4, 5, 6)), "unsupported teleport");
        Expect<GameEntityUnavailableException>(() => player.Teleport(new(4, 5, 6)));
        Expect<ArgumentOutOfRangeException>(() => player.Teleport(new(float.PositiveInfinity, 0, 0)));
        teleportSupported = true;
        healthPresent = false;
        Check(player.ReadState().Health is null && player.ReadState().MaxHealth is null, "absent health not zero");
        Expect<GameEntityUnavailableException>(() => _ = player.MaxHealth);
        healthPresent = true;
        contextReady = false;
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => _ = Players.List);
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => _ = player.Role.Type);
        contextReady = true;
        int before = nativeCalls;
        Exception? workerError = null;
        var worker = new Thread(() =>
        {
            try { _ = player.Inventory.Items; }
            catch (Exception error) { workerError = error; }
        });
        worker.Start(); worker.Join();
        Check(workerError is GameApiUnavailableException { Reason: GameApiUnavailableReason.WrongThread } && before == nativeCalls,
            "extension rejects worker before FFI");
        growListOnce = true;
        Check(Players.List.Count == 1, "bounded buffer retry");
        invalidListCount = true;
        Expect<GameApiCallException>(() => _ = Players.List);
        invalidListCount = false;
        playerGeneration += 2;
        Expect<GameEntityUnavailableException>(() => _ = player.Role.Type);
        Check(!player.TryGetNickname(out _) && !player.Movement.TryTeleport(default), "stale extension handle");
        Expect<GameEntityUnavailableException>(() => player.SetMaxHealth(1));
        Check(Player.GetByConnectionId(ConnectionId).MaxHealth == 40, "stale setter cannot change new player");
        SlForgeGame.SetApi(CreateTable());
        Check(!SlForgeGame.HasPlayerApiV1, "base reconfiguration clears extension");
        Expect<NotSupportedException>(() => _ = Players.List);
        health = 55; maxHealth = 100;
    }

    // Managed fixture emulates the ABI, not the actual Rust game implementation.
    static int Copy<T>(T[] data, T* output, int capacity, int* count) where T : unmanaged
    {
        *count = data.Length;
        if (output == null && capacity == 0) return 0;
        if (capacity < data.Length) return 4;
        for (int i = 0; i < data.Length; i++) output[i] = data[i];
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int ListHandles(IntPtr ctx, EntityHandle* output, int capacity, int* count)
    {
        int status = Status(); if (status != 0) return status;
        if (invalidListCount) { *count = int.MaxValue; return 0; }
        if (growListOnce && output != null) { growListOnce = false; *count = capacity + 1; return 4; }
        return Copy(playerPresent ? new[] { new EntityHandle((uint)ConnectionId, playerGeneration) } : Array.Empty<EntityHandle>(), output, capacity, count);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int State(IntPtr ctx, EntityHandle handle, PlayerStateNative* output)
    {
        int status = Status(); if (status != 0) return status;
        if (!ValidPlayer(handle)) return 2;
        *output = new PlayerStateNative { RoleId = 30, TeamId = 0, Alive = 1,
            X = position.X, Y = position.Y, Z = position.Z, Yaw = 90, HasHealth = healthPresent ? 1 : 0,
            Health = health, MaxHealth = maxHealth, CurrentSerial = 17, Incarnation = 7 };
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int Nickname(IntPtr ctx, EntityHandle handle, byte* output, int capacity, int* count)
    {
        int status = Status(); if (status != 0) return status;
        if (!ValidPlayer(handle)) return 2;
        return Copy(System.Text.Encoding.UTF8.GetBytes("Тест"), output, capacity, count);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int Inventory(IntPtr ctx, EntityHandle handle, InventoryEntry* output, int capacity, int* count)
    {
        int status = Status(); if (status != 0) return status;
        if (!ValidPlayer(handle)) return 2;
        return Copy(new[] { new InventoryEntry(17, 6), new InventoryEntry(18, 7) }, output, capacity, count);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int Ammo(IntPtr ctx, EntityHandle handle, AmmoEntry* output, int capacity, int* count)
    {
        int status = Status(); if (status != 0) return status;
        if (!ValidPlayer(handle)) return 2;
        return Copy(new[] { new AmmoEntry(20, 45) }, output, capacity, count);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int SetMaxHealth(IntPtr ctx, EntityHandle handle, float value)
    {
        int status = Status(); if (status != 0) return status;
        if (!float.IsFinite(value) || value < 0) return 3;
        if (!ValidPlayer(handle) || !healthPresent) return 2;
        maxHealth = value; health = Math.Min(health, value); return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int Teleport(IntPtr ctx, EntityHandle handle, float x, float y, float z)
    {
        int status = Status(); if (status != 0) return status;
        if (!float.IsFinite(x) || !float.IsFinite(y) || !float.IsFinite(z)) return 3;
        if (!ValidPlayer(handle) || !teleportSupported) return 2;
        position = new(x, y, z); return 0;
    }

    static void LookupAndStats()
    {
        var player = Player.GetByConnectionId(ConnectionId);
        Check(player.Handle.IsAssigned && player.Handle.Id == 0, "connection zero is valid");
        Check(player.ConnectionId == ConnectionId && player.NetId == NetId && player.PlayerId == PlayerId,
            "captured identity");
        Check(Players.Get(player.Handle) == player, "handle lookup equality");
        Check(SlForgeGame.TryGetPlayer(ConnectionId, out var oldApi) && oldApi == player,
            "legacy API compatibility");
        Check(!Players.TryGetByConnectionId(PlayerId, out var absent) && !absent.Handle.IsAssigned,
            "player ID is not a connection ID");
        Check(player.Exists && player.Identity == player.ReadIdentity(), "identity revalidation");
        Check(player.TryReadIdentity(out var identity) && identity == player.Identity, "try identity");
        Check(player.Health == 80 && player.Stats.Health == 80, "legacy and grouped health");
        Check(player.Stats.TryGetHealth(out var hp) && hp == 80, "try health");
        var snapshot = player.ReadSnapshot();
        Check(snapshot.Identity == identity && snapshot.Health == 80, "limited snapshot");
        player.Stats.SetHealth(150); // The real Session setter clamps at max health.
        Check(player.Health == 100 && snapshot.Health == 80, "native clamp and immutable snapshot");
        player.SetHealth(55);
        Check(player.TryReadSnapshot(out var later) && later.Health == 55, "legacy setter and new snapshot");
        var obj = player.GetGameObject();
        Check(obj.Exists && obj.NetId == NetId, "linked network object");
        Check(obj.Handle != player.Handle, "object and player have different handles");
        Check(GameObject.Get(NetId) == obj && player.TryGetGameObject(out var linked) && linked == obj,
            "object lookup and equality");
        // Legacy public constructor is retained; metadata is not authority for live operations.
        var staleMetadata = new Player(player.Handle, 999, 999, 999);
        Check(staleMetadata == player && staleMetadata.GetHashCode() == player.GetHashCode(), "handle identity");
        Check(staleMetadata.ReadIdentity() == player.Identity && staleMetadata.GetGameObject() == obj,
            "live lookup ignores fabricated cached metadata");
    }

    static void AbsenceAndErrors()
    {
        var player = Players.GetByConnectionId(ConnectionId);
        Expect<ArgumentOutOfRangeException>(() => player.SetHealth(float.NaN));
        Expect<ArgumentException>(() => player.SetHealth(-1));
        Expect<ArgumentException>(() => Players.TryGetByConnectionId(-1, out _));
        Expect<ArgumentException>(() => GameObjects.TryGet(0, out _));
        Expect<GameEntityUnavailableException>(() => Players.GetByConnectionId(123));
        Expect<GameEntityUnavailableException>(() => GameObjects.Get(123));
        healthPresent = false;
        Check(player.Exists && !player.Stats.TryGetHealth(out var hp) && hp == 0, "entity without health");
        Check(!player.TryReadSnapshot(out var snapshot) && !snapshot.Handle.IsAssigned, "missing health snapshot");
        Expect<GameEntityUnavailableException>(() => _ = player.Health);
        Expect<GameEntityUnavailableException>(() => player.SetHealth(10));
        healthPresent = true;
        infoExists = false;
        Check(!Players.TryGet(player.Handle, out var absent) && !absent.Handle.IsAssigned, "exists=0 output cleared");
        infoExists = true;
        objectVisible = false;
        Check(!GameObjects.TryGet(NetId, out var missing) && !missing.Handle.IsAssigned, "object false output cleared");
        objectVisible = true;
        contextReady = false;
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => Players.TryGetByConnectionId(ConnectionId, out _));
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => _ = player.Exists);
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => player.TryReadSnapshot(out _));
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => player.Stats.TryGetHealth(out _));
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => player.TryGetGameObject(out _));
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => player.SetHealth(10));
        contextReady = true;
        forcedStatus = 91;
        var error = Expect<GameApiCallException>(() => Players.TryGetByConnectionId(ConnectionId, out _));
        Check(error.NativeStatus == 91, "unknown status retained");
        forcedStatus = 0;
    }

    static void WrongThread()
    {
        var player = Players.GetByConnectionId(ConnectionId);
        var snapshot = player.ReadSnapshot();
        int before = nativeCalls;
        Exception? error = null;
        var worker = new Thread(() =>
        {
            try
            {
                // Copied values are safe; live operations are not.
                if (snapshot.Health != 55 || snapshot.PlayerId != PlayerId)
                    throw new Exception("snapshot values changed");
                _ = player.Health;
            }
            catch (Exception caught) { error = caught; }
        });
        worker.Start();
        worker.Join();
        Check(error is GameApiUnavailableException { Reason: GameApiUnavailableReason.WrongThread },
            "worker rejected before native dispatch");
        Check(nativeCalls == before, "no native call from worker");
    }

    static void GenerationReuse()
    {
        var old = Player.GetByConnectionId(ConnectionId);
        var oldObject = old.GetGameObject();
        playerPresent = false;
        objectPresent = false;
        Check(!old.Exists && !oldObject.Exists, "disconnect invalidates old handles");
        Check(!old.TryReadIdentity(out var identity) && !identity.Handle.IsAssigned, "stale identity");
        Check(!old.TryGetGameObject(out var absent) && !absent.Handle.IsAssigned, "stale association");
        playerGeneration += 2;
        objectGeneration += 2;
        playerPresent = true;
        objectPresent = true;
        health = 90;
        var current = Player.GetByConnectionId(ConnectionId);
        Check(current.ConnectionId == old.ConnectionId && current.NetId == old.NetId && current != old,
            "same IDs, different generation");
        Check(!old.Exists && !oldObject.Exists && current.Exists, "generation not rebound");
        Expect<GameEntityUnavailableException>(() => old.SetHealth(1));
        Expect<GameEntityUnavailableException>(() => old.GetGameObject());
        Check(current.Health == 90 && current.GetGameObject() != oldObject, "stale write cannot affect replacement");
    }

    static void Check(bool condition, string name)
    {
        if (!condition) throw new Exception("Assertion failed: " + name);
        assertions++;
    }

    static T Expect<T>(Action action) where T : Exception
    {
        try { action(); }
        catch (T error) { assertions++; return error; }
        throw new Exception("Expected " + typeof(T).Name);
    }

    static void ExpectReason(GameApiUnavailableReason reason, Action action) =>
        Check(Expect<GameApiUnavailableException>(action).Reason == reason, "unavailable reason " + reason);

    static GameApiNative CreateTable() => new()
    {
        Ctx = IntPtr.Zero,
        PlayerInfo = &Info,
        PlayerGetHealth = &ReadHealth,
        PlayerSetHealth = &WriteHealth,
        ObjectExists = &Exists,
        PlayerHandle = &ResolvePlayer,
        ObjectHandle = &ResolveObject,
    };

    static int Status()
    {
        nativeCalls++;
        return forcedStatus != 0 ? forcedStatus : contextReady ? 0 : 1;
    }

    static bool ValidPlayer(EntityHandle handle) => playerPresent &&
        handle.Id == (uint)ConnectionId && handle.Generation == playerGeneration;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int Info(IntPtr ctx, EntityHandle handle, PlayerInfoNative* output)
    {
        int status = Status();
        if (status != 0) return status;
        if (!ValidPlayer(handle)) return 2;
        *output = new PlayerInfoNative { ConnectionId = ConnectionId, NetId = NetId, PlayerId = PlayerId, Exists = infoExists ? 1 : 0 };
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int ReadHealth(IntPtr ctx, EntityHandle handle, float* output)
    {
        int status = Status();
        if (status != 0) return status;
        if (!ValidPlayer(handle) || !healthPresent) return 2;
        *output = health;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int WriteHealth(IntPtr ctx, EntityHandle handle, float value)
    {
        int status = Status();
        if (status != 0) return status;
        if (!float.IsFinite(value) || value < 0) return 3;
        if (!ValidPlayer(handle) || !healthPresent) return 2;
        health = Math.Clamp(value, 0, 100);
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int Exists(IntPtr ctx, EntityHandle handle, int* output)
    {
        int status = Status();
        if (status != 0) return status;
        *output = objectPresent && objectVisible && handle.Id == NetId && handle.Generation == objectGeneration ? 1 : 0;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int ResolvePlayer(IntPtr ctx, int connection, EntityHandle* output)
    {
        int status = Status();
        if (status != 0) return status;
        if (connection < 0) return 3;
        if (!playerPresent || connection != ConnectionId) return 2;
        *output = new EntityHandle((uint)ConnectionId, playerGeneration);
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int ResolveObject(IntPtr ctx, uint netId, EntityHandle* output)
    {
        int status = Status();
        if (status != 0) return status;
        if (netId == 0) return 3;
        if (!objectPresent || netId != NetId) return 2;
        *output = new EntityHandle(NetId, objectGeneration);
        return 0;
    }
}

sealed class CountingPlugin : Plugin
{
    public override void OnEnabled() { }
    public override void OnDisabled() { }
    public IDisposable StartPeriodic(Action tick) => RunEvery(TimeSpan.FromMilliseconds(5), tick);
}

sealed class TestConfig
{
    public int Value { get; set; } = 3;
}

sealed class ConfigPlugin : Plugin<TestConfig>
{
    public bool EnabledHook;
    protected override void OnPluginEnabled() => EnabledHook = true;
    public override void OnDisabled() { }
}
