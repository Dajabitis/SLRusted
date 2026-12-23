using System;
using System.Threading.Tasks;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace Fixtures;

public sealed class CleanPlugin : Plugin
{
    private Player _lastPlayer;
    private readonly System.Collections.Generic.List<Player> _seen = new();

    public override void OnEnabled()
    {
        Events.Player.Joined(e =>
        {
            var player = e.Player;
            if (player.Exists)
            {
                _lastPlayer = player;
                player.Broadcast("Hello from the analyzer fixture.");
            }
        });

        RunEvery(TimeSpan.FromSeconds(1), () =>
        {
            _ = Players.List.Count;
        });
    }
}
