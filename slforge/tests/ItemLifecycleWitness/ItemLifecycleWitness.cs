using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class ItemLifecycleLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_ITEM_LIFECYCLE_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    protected void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

public sealed class ItemLifecycleIdleWitness : ItemLifecycleLifecycle { }

public sealed class ItemLifecycleWitness : ItemLifecycleLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Inventory.ItemUseStarted(v => Record("typed", 17, v));
        Events.Inventory.ItemUseActivated(v => Record("typed", 18, v));
        Events.Inventory.ItemUseCancelled(v => Record("typed", 20, v));
        Events.Firearm.ReloadStarted(v => Record("typed", 23, v));
        Events.Firearm.ReloadCompleted(v => Record("typed", 24, v));
        Events.Firearm.ReloadCancelled(v => Record("typed", 25, v));
    }

    private void Record(string stage, int route, ItemUseEvent v) =>
        Append(FormattableString.Invariant($"{stage};{route};{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType}"));
    private void Record(string stage, int route, ReloadEvent v) =>
        Append(FormattableString.Invariant($"{stage};{route};{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{(v.Unloading ? 1 : 0)}"));
}
