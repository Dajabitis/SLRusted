using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class TeslaShockedNamedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_TESLA_NAMED_LOG")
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

public sealed class TeslaShockedNamedIdleWitness : TeslaShockedNamedLifecycle { }

public sealed class TeslaShockedNamedWitness : TeslaShockedNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Facility.TeslaShocked(v => Record(v));
    }

    private void Record(TeslaShockedEvent v) =>
        Append(FormattableString.Invariant($"typed;37;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.TeslaGateNetId}"));
}
