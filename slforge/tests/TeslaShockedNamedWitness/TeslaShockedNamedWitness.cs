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
        Events.TeslaShocked(v => Record("typed", v));
    }

    public override void OnTeslaShocked(TeslaShockedEvent v) => Record("virtual", v);

    private void Record(string stage, TeslaShockedEvent v) =>
        Append(FormattableString.Invariant($"{stage};37;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.TeslaGateNetId}"));
}
