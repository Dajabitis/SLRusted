using System;
using System.IO;
using System.Linq;
using SLForge.SDK;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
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
    int phase;

    public override void OnEnabled()
    {
        Commands.Register("ci-step", ctx =>
        {
            _ = RunOnServerAsync(RunPhase);
            return "queued";
        });
        Events.ItemPickedUp(e => LogLine($"picked:{e.ConnectionId}:{e.Serial}"));
        Events.ItemDropped(e => LogLine($"dropped:{e.ConnectionId}:{e.Serial}:{(int)e.Reason}"));
        Events.ItemRemoved(e => LogLine($"removed:{e.ConnectionId}:{e.Serial}:{(int)e.Cause}"));
        Events.ItemUseCompleted(e => LogLine($"use-completed:{e.ConnectionId}:{e.Serial}"));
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
    }

    void Phase0()
    {
        var p1 = Player.GetByConnectionId(1);
        RegisterType();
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
        Require(p2.TryKill(), "player 2 dies");
        LogLine("p1");
        phase = 2;
    }

    void Phase2()
    {
        // The harness consumed A with a real medkit use and picked B back up.
        Require(!itemA.Exists, "A consumed by use");
        Require(!itemA.TrySetState("zombie"), "A stale handle rejected");
        Require(itemB.TryGetState(out var state) && state == "charged:2", "B state preserved across death drop and re-pickup");
        Require(itemB.TryDestroy(), "explicit destroy B");
        Require(!itemB.TryDestroy(), "second destroy rejected");
        var p1 = Player.GetByConnectionId(1);
        itemC = SLForge.SDK.Features.Items.CustomItems.SpawnToPlayer(p1, "fixture:tonic");
        Require(itemC.TrySetState("charged:3"), "set state C");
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
        LogLine("p4");
        phase = 5;
    }
}
