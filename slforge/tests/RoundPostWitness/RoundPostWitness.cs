using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class RoundPostWitness : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_ROUND_POST_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Events.RoundStarted(v => Append($"typed;29;{v.PlayersSpawned}"));
        Events.RoundEnded(v => Append($"typed;30;{(int)v.Winner}"));
        Events.RoundRestarted(_ => Append("typed;63;-"));
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");
    public override void OnRoundStarted(RoundStartedEvent v) => Append($"virtual;29;{v.PlayersSpawned}");
    public override void OnRoundEnded(RoundEndedEvent v) => Append($"virtual;30;{(int)v.Winner}");
    public override void OnRoundRestarted(RoundRestartedEvent v) => Append("virtual;63;-");

    private void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}
