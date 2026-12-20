using System;
using System.IO;
using System.Collections.Generic;
using System.Text;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class ItemCompletedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_ITEM_COMPLETED_LOG")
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

public sealed class ItemCompletedIdleWitness : ItemCompletedLifecycle { }

public sealed class ItemUseCompletedWitness : ItemCompletedLifecycle
{
    private readonly List<ItemUseCompletedEvent> snapshots = new();

    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.ItemUseCompleted(v =>
        {
            snapshots.Add(v);
            Append("typed;" + Row(v));
        });
    }

    public override void OnItemUseCompleted(ItemUseCompletedEvent v) => Append("virtual;" + Row(v));

    public override void OnDisabled()
    {
        // Read actual event objects again after all native buffer lifetimes ended.
        foreach (var snapshot in snapshots) Append("retained;" + Row(snapshot));
        base.OnDisabled();
    }

    private static string Bytes(string? value) =>
        value is null ? "-" : Convert.ToHexString(Encoding.UTF8.GetBytes(value));

    private static string Row(ItemUseCompletedEvent v) =>
        FormattableString.Invariant($"{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{v.CustomGeneration};{v.CustomTypeGeneration};{Bytes(v.CustomTypeId)};{Bytes(v.CustomState)}");
}
