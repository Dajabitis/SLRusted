using SLForge.SDK.Plugin;

public sealed class RoundHooksPlugin : Plugin
{
    private int deathsThisRound;

    public override void OnEnabled()
    {
        Events.Server.RoundStarted(e =>
        {
            deathsThisRound = 0;
            Log.Info($"round started, spawned={e.PlayersSpawned}");
            var reads = Context.GameReads;
            if (reads.HasPlayerRoster)
                TryPostToOwner(() => Log.Info($"roster size: {reads.ReadPlayerRoster().Count}"));
        });

        Events.Player.Died(_ =>
        {
            deathsThisRound++;
            if (deathsThisRound is 1 or 10 or 25)
                Log.Info($"death #{deathsThisRound} this round");
        });

        Commands.Register("rounddeaths", _ => $"deaths this round: {deathsThisRound}");

        RunEvery(TimeSpan.FromSeconds(60), () => Log.Info($"deaths this round so far: {deathsThisRound}"));
    }

    public override void OnDisabled() => Log.Info("disabled");
}
