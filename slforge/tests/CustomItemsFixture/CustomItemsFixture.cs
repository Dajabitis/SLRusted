using System;
using System.IO;
using System.Linq;
using SLForge.SDK;
using SLForge.SDK.Events;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

/// <summary>
/// Custom items lifecycle fixture driven by the gameplay round-trip harness:
/// phases advance one `ci-step` plugin command at a time (queued onto the
/// owner thread), while the harness injects real search/use packets between
/// phases. Expected shape of the log file:
///   p0 (register+spawn+drop B) -> picked/dropped lines -> p1 (transfer ok, p2 killed)
///   -> p2 (A consumed by use, B destroyed, C spawned) -> reload ->
///   p3 (stale C rejected by the new generation, D spawned) -> restart -> p4.
/// </summary>
public sealed class CustomItemsFixture : Plugin
{
    CustomItemType? registration;
    CustomItemInstance itemA;
    CustomItemInstance itemB;
    CustomItemInstance itemC;
    ushort staleSerialC;
    const string Regen = "fixture:regen";
    CustomEffectType? effectType;
    CustomEffectInstance other, regen, stack, restartedProbe;
    CustomEffectAppliedEvent? appliedRegen;
    int phase;

    public override void OnEnabled()
    {
        Commands.Register("ci-step", ctx =>
        {
            _ = RunOnServerAsync(RunPhase);
            return "queued";
        });
        Events.Inventory.ItemPickedUp(e => LogLine($"picked:{e.ConnectionId}:{e.Serial}"));
        Events.Inventory.ItemDropped(e => LogLine($"dropped:{e.ConnectionId}:{e.Serial}:{(int)e.Reason}"));
        Events.Inventory.ItemRemoved(e => LogLine($"removed:{e.ConnectionId}:{e.Serial}:{(int)e.Cause}"));
        Events.Effect.BeforeCustomEffectApplied(e =>
        {
            if (e.TypeId != Regen) return;
            if (e.Intensity == 99) { e.Cancel(); LogLine("fx-cancel"); }
            else if (e.Intensity == 2)
            {
                e.SetIntensity(3);
                e.SetHealPerSecond(8);
                // Re-entry during apply must not permit direct access to
                // the borrowed Session. Use the deferred owner work path.
                try { _ = Player.GetByConnectionId(e.ConnectionId); }
                catch (GameApiUnavailableException) { LogLine("fx-reentry-rejected"); }
            }
        });
        Events.Effect.CustomEffectApplied(e =>
        {
            LogLine($"fx-applied:{e.ConnectionId}:{e.InstanceGeneration}");
            if (e.Intensity == 3) appliedRegen = e;
        });
        Events.Effect.CustomEffectTicked(e => LogLine($"fx-tick:{e.ConnectionId}:{e.InstanceGeneration}"));
        Events.Effect.CustomEffectRemoved(e => LogLine($"fx-removed:{e.ConnectionId}:{e.InstanceGeneration}:{e.Cause}"));
        Events.Inventory.ItemUseCompleted(e =>
        {
            LogLine($"use-completed:{e.ConnectionId}:{e.Serial}");
            // The serial is retired by completion; use the captured tonic
            // identity, not a late lookup of a possibly recycled serial.
            if (e.Serial != itemA.Serial || phase != 2) return;
            _ = RunOnServerAsync(() => OnTonicUsed(e.IncarnationIdentity));
        });
        _ = RunOnServerAsync(Boot);
    }

    public override void OnDisabled() { }

    string LogPath => Path.Combine(DataDirectory!, "ci-log.txt");

    void LogLine(string line)
    {
        Directory.CreateDirectory(DataDirectory!);
        File.AppendAllText(LogPath, line + "\n");
    }

    string[] ReadLog() => File.Exists(LogPath) ? File.ReadAllLines(LogPath) : [];

    static void Require(bool condition, string what)
    {
        if (!condition) throw new InvalidOperationException("CustomItemsFixture: " + what);
    }

    void Boot()
    {
        // After a reload the new generation must not replay the first cycle:
        // the p2 line proves the previous generation completed its chain.
        if (ReadLog().Any(l => l.StartsWith("p2:", StringComparison.Ordinal)))
            PhaseAfterReload();
        else
            Phase0();
    }

    void RegisterType()
    {
        registration = CustomItems.Register("fixture:tonic", ItemTypeId.Medkit);
        effectType = CustomEffects.Register(Regen, 0.5f);
    }

    void Phase0()
    {
        var p1 = Player.GetByConnectionId(1);
        RegisterType();
        var p2 = Player.GetByConnectionId(2);
        var first = CustomEffects.Apply(p1, Regen, 1, 60, 0, "one");
        other = CustomEffects.Apply(p2, Regen, 1, 60, 0, "two");
        Require(first.Generation != other.Generation && first.TrySetState("changed")
            && other.ReadSnapshot().State == "two", "independent players");
        Require(first.TryRemove() && !first.TryRemove() && !first.Exists, "manual removal");
        Require(!CustomEffects.TryApply(p1, Regen, 99, 60, 5, "", out var cancelled)
            && !cancelled.IsAssigned && CustomEffects.GetInstances(p1, Regen).Count == 0,
            "cancelled before never publishes a stack");
        LogLine($"fx-players:{first.Generation}:{other.Generation}");
        itemA = SLForge.SDK.Features.Items.CustomItems.SpawnToPlayer(p1, "fixture:tonic");
        itemB = SLForge.SDK.Features.Items.CustomItems.SpawnToPlayer(p1, "fixture:tonic");
        Require(itemA.TrySetState("charged:1"), "set state A");
        Require(itemB.TrySetState("charged:2"), "set state B");
        Require(p1.Inventory.TryDrop(itemB.Serial), "drop B");
        LogLine($"p0:{itemA.Serial}:{itemA.Generation}:{itemB.Serial}:{itemB.Generation}");
        phase = 1;
    }

    void RunPhase()
    {
        switch (phase)
        {
            case 1: Phase1(); break;
            case 2: Phase2(); break;
            case 4: Phase4AfterRestart(); break;
            default: throw new InvalidOperationException($"CustomItemsFixture: unexpected phase {phase}");
        }
    }

    void Phase1()
    {
        var p2 = Player.GetByConnectionId(2);
        Require(itemB.Exists, "B still exists after transfer");
        Require(itemB.TryGetState(out var state) && state == "charged:2", "B state preserved across pickup by player 2");
        Require(p2.Inventory.Snapshots.Any(s => s.Serial == itemB.Serial), "B held by player 2");
        Require(other.Exists, "effect on player 2 live before death");
        Require(p2.TryKill(), "player 2 dies");
        Require(!other.Exists && !other.TrySetState("dead"), "death removes stacks");
        LogLine("p1");
        phase = 2;
    }

    void OnTonicUsed(PlayerIncarnationIdentity identity)
    {
        var player = identity.Resolve();
        regen = CustomEffects.Apply(player, Regen, 2, 0.5f, 1, "tonic");
        Require(regen.ReadSnapshot() == new CustomEffectSnapshot(Regen, 3, 0.5f, 8, "tonic"),
            "before event changes intensity and heal");
        Require(appliedRegen != null && appliedRegen.TryGetInstance(out var live) && live == regen,
            "typed applied event resolves original handle on owner drain");
        Require(regen.TryExtend(0.5f) && regen.TrySetState("active"), "extend and set state");
        stack = CustomEffects.Apply(player, Regen, 1, 0.5f, 4, "stack");
        Require(stack.Generation != regen.Generation && stack.ReadSnapshot().State == "stack"
            && regen.ReadSnapshot().State == "active"
            && CustomEffects.GetInstances(player, Regen).SequenceEqual(new[] { regen, stack }),
            "two independent stacks in application order");
        LogLine($"fx-use:{regen.Generation}:{stack.Generation}");
    }

    void Phase2()
    {
        Require(regen.IsAssigned && stack.IsAssigned && !regen.Exists && !stack.Exists
            && !regen.TrySetState("expired") && !stack.TryUpdateParams(1, 1, 1), "expiry rejects stale handles");
        // The harness consumed A with a real medkit use and picked B back up.
        Require(!itemA.Exists, "A consumed by use");
        Require(!itemA.TrySetState("zombie"), "A stale handle rejected");
        Require(itemB.TryGetState(out var state) && state == "charged:2", "B state preserved across death drop and re-pickup");
        Require(itemB.TryDestroy(), "explicit destroy B");
        Require(!itemB.TryDestroy(), "second destroy rejected");
        var p1 = Player.GetByConnectionId(1);
        itemC = SLForge.SDK.Features.Items.CustomItems.SpawnToPlayer(p1, "fixture:tonic");
        Require(itemC.TrySetState("charged:3"), "set state C");
        var reloadProbe = CustomEffects.Apply(p1, Regen, 1, 60, 0);
        LogLine($"fx-reload:{reloadProbe.Incarnation}:{reloadProbe.Generation}:{effectType!.Generation}");
        LogLine($"p2:{itemC.Serial}:{itemC.Generation}");
        phase = 4;
    }

    void PhaseAfterReload()
    {
        // New generation: the previous generation's live instance C was
        // destroyed by unload cleanup; its handle must stay rejected.
        var p2Line = ReadLog().Last(l => l.StartsWith("p2:", StringComparison.Ordinal));
        var parts = p2Line.Split(':');
        ushort staleSerial = ushort.Parse(parts[1]);
        staleSerialC = staleSerial;
        Require(!SLForge.SDK.Features.Items.CustomItems.TryGetTypeId(staleSerial, out _), "C type gone after reload");
        RegisterType();
        var p1 = Player.GetByConnectionId(1);
        var itemD = SLForge.SDK.Features.Items.CustomItems.SpawnToPlayer(p1, "fixture:tonic");
        Require(itemD.TrySetState("charged:4"), "set state D");
        Require(CustomEffects.GetInstances(p1, Regen).Count == 0, "old generation cleared on reload");
        restartedProbe = CustomEffects.Apply(p1, Regen, 1, 60, 0);
        LogLine($"fx-restart:{restartedProbe.Generation}:{effectType!.Generation}");
        LogLine($"p3:{itemD.Serial}:{itemD.Generation}");
        phase = 4;
    }

    void Phase4AfterRestart()
    {
        // Same plugin instance, replacement Session: nothing from the old
        // round resolves anymore. (itemC is generation-local; the stale
        // serial recovered from the log is the cross-generation probe.)
        Require(!SLForge.SDK.Features.Items.CustomItems.TryGetTypeId(staleSerialC, out _), "C type observation empty after restart");
        Require(!SLForge.SDK.Features.Items.CustomItems.TryGetTypeId(itemC.Serial, out _), "C handle type observation empty after restart");
        var player = Player.GetByConnectionId(1);
        Require(restartedProbe.IsAssigned && !restartedProbe.Exists && !restartedProbe.TryRemove(),
            "old round handle rejected");
        Require(CustomEffects.GetInstances(player, Regen).Count == 0, "new round has no old instances");
        var fresh = CustomEffects.Apply(player, Regen, 1, 60, 0);
        Require(fresh.Generation != restartedProbe.Generation && fresh.Exists, "registration survived restart");
        Require(effectType!.Unregister() && !fresh.Exists && !effectType.Unregister(), "explicit type disposal");
        LogLine($"fx-fresh:{fresh.Generation}");
        effectType = CustomEffects.Register(Regen, 0.5f);
        var unloadProbe = CustomEffects.Apply(player, Regen, 1, 60, 0);
        LogLine($"fx-unload:{unloadProbe.Incarnation}:{unloadProbe.Generation}");
        LogLine("p4");
        phase = 5;
    }
}
