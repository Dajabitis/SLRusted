using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class PocketWitnessLifetime : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_POCKET_LOG")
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

public sealed class PocketPostIdleWitness : PocketWitnessLifetime { }

public sealed class PocketPostWitness : PocketWitnessLifetime
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.PocketDimensionCaptured(v => Capture("typed", v));
        Events.PocketDimensionEscaped(v => Record("typed", 44, v.IncarnationIdentity));
        Events.PocketDimensionFailed(v => Record("typed", 45, v.IncarnationIdentity));
    }
    public override void OnPocketDimensionCaptured(PocketDimensionCapturedEvent v) => Capture("virtual", v);
    public override void OnPocketDimensionEscaped(PocketDimensionEscapedEvent v) => Record("virtual", 44, v.IncarnationIdentity);
    public override void OnPocketDimensionFailed(PocketDimensionFailedEvent v) => Record("virtual", 45, v.IncarnationIdentity);
    private static string Actor(PlayerIncarnationIdentity? id) => id is { } v
        ? FormattableString.Invariant($"{v.ConnectionId};{v.NetId};{v.PlayerId};{v.Incarnation}")
        : "-1;0;0;0";
    private void Capture(string stage, PocketDimensionCapturedEvent v) =>
        Append(FormattableString.Invariant($"{stage};43;{Actor(v.IncarnationIdentity)};{Actor(v.AttackerIdentity)}"));
    private void Record(string stage, int route, PlayerIncarnationIdentity v) =>
        Append(FormattableString.Invariant($"{stage};{route};{Actor(v)}"));
}
