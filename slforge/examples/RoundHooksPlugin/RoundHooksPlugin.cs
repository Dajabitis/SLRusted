using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

public sealed class RoundHooksPlugin : Plugin
{
    readonly List<IDisposable> registrations = new(4);
    int deathsThisRound;

    public override void OnEnabled()
    {
        // Use the event data here. Defer live game API calls to the owner-command phase.
        registrations.Add(Events.RoundStarted(e =>
        {
            deathsThisRound = 0;
            Log.Info($"round started, spawned={e.PlayersSpawned}; death counter reset");
        }));

        registrations.Add(Events.PlayerDied(_ =>
        {
            deathsThisRound++;
            if (deathsThisRound is 1 or 10 or 25)
                Log.Info($"death #{deathsThisRound} this round");
        }));

        registrations.Add(Commands.Register("rounddeaths", _ => $"deaths this round: {deathsThisRound}"));

        // The timer waits asynchronously; its callback runs on the owner thread.
        registrations.Add(RunEvery(TimeSpan.FromSeconds(60), () =>
            Log.Info($"deaths this round so far: {deathsThisRound}")));
    }

    public override void OnRoundStarted(RoundStartedEvent started)
    {
        // The legacy virtual runs after this plugin's typed handler.
        Log.Info($"legacy virtual: round started, spawned={started.PlayersSpawned}");

        // Queue once, never wait on the owner thread. Read the current roster inside
        // the callback rather than capturing live Player objects during dispatch.
        _ = TryPostToOwner(() =>
        {
            foreach (var player in Players.List)
                if (player.Role.IsAlive)
                    player.SendBroadcast("Round started — good luck!");
        });
    }

    public override void OnDisabled()
    {
        // The host also cleans up on unload. Keep explicit registrations removable
        // when this example is adapted to stop a feature before the plugin unloads.
        for (int i = registrations.Count - 1; i >= 0; --i)
            registrations[i].Dispose();
        registrations.Clear();
        Log.Info("disabled");
    }
}
