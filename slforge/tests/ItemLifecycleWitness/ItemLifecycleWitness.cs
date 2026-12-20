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
        Events.ItemUseStarted(v => Record("typed", 17, v));
        Events.ItemUseActivated(v => Record("typed", 18, v));
        Events.ItemUseCancelled(v => Record("typed", 20, v));
        Events.ReloadStarted(v => Record("typed", 23, v));
        Events.ReloadCompleted(v => Record("typed", 24, v));
        Events.ReloadCancelled(v => Record("typed", 25, v));
    }

    public override void OnItemUseStarted(ItemUseStartedEvent v) => Record("virtual", 17, v);
    public override void OnItemUseActivated(ItemUseActivatedEvent v) => Record("virtual", 18, v);
    public override void OnItemUseCancelled(ItemUseCancelledEvent v) => Record("virtual", 20, v);
    public override void OnReloadStarted(ReloadStartedEvent v) => Record("virtual", 23, v);
    public override void OnReloadCompleted(ReloadCompletedEvent v) => Record("virtual", 24, v);
    public override void OnReloadCancelled(ReloadCancelledEvent v) => Record("virtual", 25, v);

    private void Record(string stage, int route, ItemUseEvent v) =>
        Append(FormattableString.Invariant($"{stage};{route};{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType}"));
    private void Record(string stage, int route, ReloadEvent v) =>
        Append(FormattableString.Invariant($"{stage};{route};{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{(v.Unloading ? 1 : 0)}"));
}
