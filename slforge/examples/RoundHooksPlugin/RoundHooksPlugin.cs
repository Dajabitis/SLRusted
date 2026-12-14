using SLForge.SDK;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

// Exercises the round lifecycle surface: the typed RoundStarted subscription
// (interest-gated in the Rust host), the legacy OnRoundStarted virtual, the
// after-only PlayerDied event, and lifetime-bound periodic work. All handlers
// are dispatch-time: they only count and log; anything touching live players
// is queued with RunOnServerAsync and re-resolved by incarnation.
public sealed class RoundHooksPlugin : Plugin
{
    int deathsThisRound;

    public override void OnEnabled()
    {
        Events.RoundStarted(e =>
        {
            deathsThisRound = 0;
            Log.Info($"round started, spawned={e.PlayersSpawned}; death counter reset");
        });

        Events.PlayerDied(e =>
        {
            deathsThisRound++;
            if (deathsThisRound is 1 or 10 or 25)
                Log.Info($"death #{deathsThisRound} this round");
        });

        Commands.Register("rounddeaths", _ => $"deaths this round: {deathsThisRound}");

        // Background cadence bound to this generation: cancelled on unload.
        RunEvery(TimeSpan.FromSeconds(60), () =>
            Log.Info($"deaths this round so far: {deathsThisRound}"));
    }

    public override void OnRoundStarted(RoundStartedEvent started)
    {
        // Legacy virtual runs after the typed handlers above.
        Log.Info($"legacy virtual: round started, spawned={started.PlayersSpawned}");
        _ = RunOnServerAsync(() =>
        {
            foreach (var player in Players.List)
                if (player.Role.IsAlive)
                    player.SendBroadcast("Round started — good luck!");
        });
    }

    public override void OnDisabled() => Log.Info("disabled");
}
