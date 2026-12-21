using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public class RoundPostWitness : Plugin
{
    private string? file;
    private int owner;

    protected virtual bool ObserveRoundRestarted => true;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_ROUND_POST_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Events.Server.RoundStarted(v => Append($"typed;29;{v.PlayersSpawned}"));
        Events.Server.RoundEnded(v => Append($"typed;30;{(int)v.Winner}"));
        if (ObserveRoundRestarted)
        {
            Events.Server.RoundRestarted(_ => Append("typed;63;-"));
        }
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    protected void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

public sealed class RoundRestartIdleWitness : RoundPostWitness
{
    protected override bool ObserveRoundRestarted => false;
}

public sealed class RoundRequestWitness : RoundPostWitness
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Server.RoundRestartRequested(v => Append($"typed;62;{(v.Automatic ? 1 : 0)}"));
    }
}
