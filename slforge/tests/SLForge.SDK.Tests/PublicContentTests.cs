using SLForge.SDK.Events;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

internal static unsafe partial class Program
{
    sealed class ContentProbe : Plugin
    {
        public readonly List<string> Calls = new();
        public bool RejectStart;
        public bool? RemovedCanReachPlayer;
        public IDisposable Observe() => OnItemUsed<ProbeItem>(e => Calls.Add("observer:" + e.State));
        public override void OnEnabled() { }
        public override void OnDisabled() { }
    }

    sealed class ProbeItem : CustomItem
    {
        public override string Id => "dx:probe";
        public override ItemTypeId Appearance => ItemTypeId.Medkit;
        public override void OnUsed(ItemUsedEvent ev) =>
            ((ContentProbe)Plugin).Calls.Add("item:" + ev.State);
    }

    sealed class ProbeEffect : CustomEffect
    {
        int count;
        public override string Id => "dx:periodic";
        public override float TickInterval => 0.5f;
        public override void OnApplied()
        {
            var probe = (ContentProbe)Plugin;
            if (probe.RejectStart) throw new InvalidOperationException("test: rejected setup");
            probe.Calls.Add("start:" + State);
        }
        public override void OnTick() => ((ContentProbe)Plugin).Calls.Add($"tick:{++count}:{Intensity}");
        public override void OnRemoved()
        {
            var probe = (ContentProbe)Plugin;
            probe.RemovedCanReachPlayer = TryGetPlayer(out _);
            if (probe.RemovedCanReachPlayer == false)
                Expect<GameEntityUnavailableException>(() => _ = Player);
            probe.Calls.Add("end:" + RemovalCause);
        }
    }

    static void PublicContentTests(Player player)
    {
        var probe = new ContentProbe { Id = "dx-probe" };
        void Drain()
        {
            while (probe.OwnerWork.DrainOne(out var error))
                if (error is not null) throw error;
        }

        using var itemType = probe.CustomItems.Register<ProbeItem>();
        Expect<ArgumentException>(() => player.Inventory.Add<ProbeItem>("invalid\0state"));
        Expect<ArgumentOutOfRangeException>(() => player.Inventory.Add<ProbeItem>(new string('x', 16385)));
        var item = player.Inventory.Add<ProbeItem>("a");
        Check(item.State == "a", "initial item state");
        item.State = "dose:13";

        ItemUseCompletedEvent Used(ulong typeGeneration, ulong incarnation = 7) => new(ConnectionId, NetId, PlayerId, incarnation,
            item.Serial, ItemTypeId.Medkit, itemType.Id, "dose:13", item.Generation, typeGeneration);
        probe.EventChannels.ItemUse.CompletedChannel.Publish(Used(itemType.Generation + 1));
        probe.EventChannels.ItemUse.CompletedChannel.Publish(new(ConnectionId, NetId, PlayerId, 7, item.Serial, ItemTypeId.Medkit));
        Check(!probe.OwnerWork.HasPending, "ignore stale and vanilla uses with the same serial");
        var observed = probe.Observe();
        probe.EventChannels.ItemUse.CompletedChannel.Publish(Used(itemType.Generation, 0));
        Check(!probe.OwnerWork.HasPending, "incomplete item identity cannot fall back to connection lookup");
        probe.EventChannels.ItemUse.CompletedChannel.Publish(Used(itemType.Generation));
        Check(probe.Calls.Count == 0, "item callbacks deferred");
        observed.Dispose();
        item.Destroy();
        Drain();
        Check(probe.Calls.SequenceEqual(["item:dose:13"]), "consumed item state and disposed observer");
        // Even a same-role replacement rotates the native player incarnation (now 7).
        probe.EventChannels.ItemUse.CompletedChannel.Publish(Used(itemType.Generation, 6));
        Drain();
        Check(probe.Calls.Count == 1, "same-role replacement discards pending item callback");
        probe.EventChannels.ItemUse.CompletedChannel.Publish(Used(itemType.Generation));
        playerPresent = false;
        try { Drain(); }
        finally { playerPresent = true; }
        Check(probe.Calls.Count == 1, "disconnect discards a pending item callback");
        probe.EventChannels.ItemUse.CompletedChannel.Publish(Used(itemType.Generation));
        Check(itemType.Unregister(), "unregister typed item");
        Drain();
        Check(probe.Calls.Count == 1 && !probe.EventChannels.ItemUse.CompletedChannel.HasSubscribers,
            "no pending item callback or interest after type retirement");
        probe.Calls.Clear();

        using var effectType = probe.CustomEffects.Register<ProbeEffect>();
        var plain = probe.CustomEffects.Apply(player, effectType.Id, 1, 2, state: "plain");
        Check(plain.ReadSnapshot().HealPerSecond == 0 && plain.TryRemove(), "plain effect defaults to zero healing");
        Check(probe.CustomEffects.TryApply(player, effectType.Id, 1, 2, out var neutral)
            && neutral.ReadSnapshot().HealPerSecond == 0 && neutral.TryRemove(), "registry TryApply needs no rate");
        Check(CustomEffects.TryApply(player, effectType.Id, 1, 2, out var other, "opaque")
            && other.ReadSnapshot().State == "opaque" && other.TryRemove(), "static TryApply accepts optional state");
        var legacy = CustomEffects.Apply(player, effectType.Id, 1, 2, 4, "legacy");
        legacy.UpdateParams(2, 5);
        Check(legacy.TryUpdateParams(3, 10)
            && legacy.ReadSnapshot() == new CustomEffectSnapshot(effectType.Id, 3, 10, 4, "legacy")
            && legacy.TryRemove(), "generic refresh preserves explicit compatibility rate and state");
        var instance = player.Effects.Apply<ProbeEffect>(duration: 2, intensity: 3, state: "stack");
        Check(instance.ReadSnapshot().HealPerSecond == 0 && player.Effects.Has<ProbeEffect>(),
            "generic behavior has no built-in healing");
        var start = new CustomEffectAppliedEvent(ConnectionId, NetId, PlayerId, 7,
            effectType.Id, instance.Generation, 3, 2);
        var tick = new CustomEffectTickedEvent(ConnectionId, NetId, PlayerId, 7,
            effectType.Id, instance.Generation, 3, 1);
        probe.EventChannels.CustomEffectAppliedChannel.Publish(new(ConnectionId, NetId, PlayerId, 0,
            effectType.Id, instance.Generation, 3, 2));
        Check(!probe.OwnerWork.HasPending, "incomplete effect identity cannot start a behavior");
        probe.EventChannels.CustomEffectAppliedChannel.Publish(new(ConnectionId, NetId, PlayerId, 6,
            effectType.Id, instance.Generation, 3, 2));
        Drain();
        Check(probe.Calls.Count == 0, "effect from a previous incarnation cannot start");

        // A failed owner admission must not leave a phantom behavior receiving future ticks.
        for (int i = 0; i < 64; i++) probe.OwnerWork.Post(static () => { });
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        Drain();
        probe.EventChannels.CustomEffectTickedChannel.Publish(tick);
        Check(!probe.OwnerWork.HasPending, "queue rejection retires pending behavior");
        probe.RejectStart = true;
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        Check(probe.OwnerWork.DrainOne(out var error) && error is InvalidOperationException,
            "setup error reaches owner drain");
        probe.EventChannels.CustomEffectTickedChannel.Publish(tick);
        Check(!probe.OwnerWork.HasPending, "no ticking a partially initialized object");
        probe.RejectStart = false;
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        Drain();
        probe.EventChannels.CustomEffectTickedChannel.Publish(tick);
        probe.EventChannels.CustomEffectTickedChannel.Publish(tick);
        Drain();
        Check(probe.Calls.SequenceEqual(["start:stack", "tick:1:3", "tick:2:3"]),
            "one managed state object across ticks");
        probe.EventChannels.CustomEffectTickedChannel.Publish(tick);
        Check(player.Effects.Remove<ProbeEffect>() == 1 && !player.Effects.Has<ProbeEffect>(), "remove typed stack");
        probe.EventChannels.CustomEffectRemovedChannel.Publish(new(ConnectionId, NetId, PlayerId, 7, effectType.Id,
            instance.Generation, CustomEffectRemovedCause.Manual));
        Drain();
        Check(probe.Calls.Count == 4 && probe.Calls.Last() == "end:Manual" && probe.RemovedCanReachPlayer == true,
            "manual removal invalidates an already queued tick");

        void ExpireBeforeDrain()
        {
            probe.EventChannels.CustomEffectTickedChannel.Publish(tick);
            probe.EventChannels.CustomEffectTickedChannel.Publish(new(ConnectionId, NetId, PlayerId, 7,
                effectType.Id, instance.Generation, 3, 0));
            instance.Remove();
            probe.EventChannels.CustomEffectRemovedChannel.Publish(new(ConnectionId, NetId, PlayerId, 7,
                effectType.Id, instance.Generation, CustomEffectRemovedCause.Expired));
        }

        probe.Calls.Clear();
        instance = player.Effects.Apply<ProbeEffect>(duration: 2, intensity: 3, state: "early");
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        ExpireBeforeDrain();
        Drain();
        Check(probe.Calls.Count == 0, "expired before first drain: no behavior was started");
        instance = player.Effects.Apply<ProbeEffect>(duration: 2, intensity: 3, state: "late");
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        Drain();
        ExpireBeforeDrain();
        Drain();
        Check(probe.Calls.SequenceEqual(["start:late", "tick:1:3", "tick:2:3", "end:Expired"]),
            "expiry retains accepted ticks after setup, including the final tick, in order");

        instance = player.Effects.Apply<ProbeEffect>(duration: 2, intensity: 3, state: "old");
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        Drain();
        ExpireBeforeDrain();
        playerGeneration++;
        try { Drain(); }
        finally { playerGeneration--; }
        Check(probe.Calls.Count == 6 && probe.Calls.Last() == "end:Expired", "replaced players invalidate queued ticks");
        Check(probe.RemovedCanReachPlayer == false, "deferred removal cannot address a new life on the same connection");

        instance = player.Effects.Apply<ProbeEffect>(duration: 2, intensity: 3, state: "previous-role");
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        Drain();
        instance.Remove();
        probe.EventChannels.CustomEffectRemovedChannel.Publish(new(ConnectionId, NetId, PlayerId, 7, effectType.Id,
            instance.Generation, CustomEffectRemovedCause.RoleChanged));
        Drain();
        Check(probe.Calls.Last() == "end:RoleChanged" && probe.RemovedCanReachPlayer == false,
            "a stale role on the same connection cannot receive a removal broadcast");
        probe.Calls.Clear();
        instance = player.Effects.Apply<ProbeEffect>(duration: 2, intensity: 3, state: "unregistered");
        probe.EventChannels.CustomEffectAppliedChannel.Publish(start);
        Drain();
        probe.EventChannels.CustomEffectTickedChannel.Publish(tick);
        instance.Remove();
        effectType.Dispose();
        Drain();
        Check(probe.Calls.SequenceEqual(["start:unregistered"]),
            "registration retirement suppresses pending ticks even without a removal notification");
        Check(!probe.EventChannels.CustomEffectAppliedChannel.HasSubscribers && !probe.EventChannels.CustomEffectRemovedChannel.HasSubscribers
            && !probe.EventChannels.CustomEffectTickedChannel.HasSubscribers, "no interest after last typed effect disposed");
        probe.ClearEventSubscriptions();
        probe.ClearCustomItemRegistrations();
        probe.ClearCustomEffectRegistrations();
        Expect<ObjectDisposedException>(() => probe.CustomEffects.Register<ProbeEffect>());
        Expect<ObjectDisposedException>(() => probe.CustomItems.Register<ProbeItem>());
    }
}
