using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;

public abstract class RadioToggledNamedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_RADIO_TOGGLED_LOG")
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

public sealed class RadioToggledNamedIdleWitness : RadioToggledNamedLifecycle { }

public sealed class RadioToggledNamedWitness : RadioToggledNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Inventory.RadioToggled(Record);
    }

    private void Record(RadioToggledEvent v)
    {
        if (v.ItemType != ItemTypeId.Radio)
            throw new InvalidOperationException("RadioToggled must carry ItemTypeId.Radio.");
        if (v.ConnectionId < 0 || v.Serial > ushort.MaxValue)
            throw new InvalidOperationException("Invalid connection or serial.");
        if (v.ConnectionId != v.IncarnationIdentity.ConnectionId
            || v.NetId != v.IncarnationIdentity.NetId
            || v.PlayerId != v.IncarnationIdentity.PlayerId
            || v.PlayerIncarnation != v.IncarnationIdentity.Incarnation)
            throw new InvalidOperationException("Identity projection mismatch.");
        Append(FormattableString.Invariant(
            $"typed;55;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{(v.Enabled ? 1 : 0)};{(int)v.Range};{v.Range}"));
    }
}
