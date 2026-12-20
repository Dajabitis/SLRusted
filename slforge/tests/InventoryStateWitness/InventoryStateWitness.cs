using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class InventoryStateLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_INVENTORY_STATE_LOG")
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

public sealed class InventoryStateIdleWitness : InventoryStateLifecycle { }

public sealed class InventoryStateWitness : InventoryStateLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.ItemSelected(v => Record("typed", v));
        Events.ItemRemoved(v => Record("typed", v));
        Events.AttachmentChanged(v => Record("typed", v));
    }

    public override void OnItemSelected(ItemSelectedEvent v) => Record("virtual", v);
    public override void OnItemRemoved(ItemRemovedEvent v) => Record("virtual", v);
    public override void OnAttachmentChanged(AttachmentChangedEvent v) => Record("virtual", v);

    private void Record(string stage, ItemSelectedEvent v) =>
        Append(FormattableString.Invariant($"{stage};15;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{v.PreviousSerial};{(int)v.PreviousType}"));
    private void Record(string stage, ItemRemovedEvent v) =>
        Append(FormattableString.Invariant($"{stage};16;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{(int)v.Cause}"));
    private void Record(string stage, AttachmentChangedEvent v) =>
        Append(FormattableString.Invariant($"{stage};22;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{v.OldCode};{v.NewCode}"));
}
