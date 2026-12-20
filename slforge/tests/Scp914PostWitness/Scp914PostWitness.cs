using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class Scp914PostWitness : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_SCP914_POST_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Events.Scp914Activated(v => Activated("typed", v));
        Events.Scp914KnobChanged(v => Knob("typed", v));
        Events.Scp914CycleCompleted(v => Completed("typed", v));
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");
    public override void OnScp914Activated(Scp914ActivatedEvent v) => Activated("virtual", v);
    public override void OnScp914KnobChanged(Scp914KnobChangedEvent v) => Knob("virtual", v);
    public override void OnScp914CycleCompleted(Scp914CycleCompletedEvent v) => Completed("virtual", v);

    private static string Actor(PlayerIncarnationIdentity? id) => id is { } v
        ? FormattableString.Invariant($"{v.ConnectionId};{v.NetId};{v.PlayerId};{v.Incarnation}")
        : "-1;0;0;0";
    private void Activated(string stage, Scp914ActivatedEvent v) =>
        Append(FormattableString.Invariant($"{stage};48;{Actor(v.IncarnationIdentity)};{(int)v.Setting}"));
    private void Knob(string stage, Scp914KnobChangedEvent v) =>
        Append(FormattableString.Invariant($"{stage};64;{Actor(v.IncarnationIdentity)};{(int)v.Previous};{(int)v.Current}"));
    private void Completed(string stage, Scp914CycleCompletedEvent v) =>
        Append(FormattableString.Invariant($"{stage};68;{Actor(v.ActorIdentity)};{(int)v.Setting};{v.Mode}"));

    private void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

// A real active generation without either a typed subscription or a legacy override.
public sealed class Scp914PostIdleWitness : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_SCP914_POST_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    private void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}
