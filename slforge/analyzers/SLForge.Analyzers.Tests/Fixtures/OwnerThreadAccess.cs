using System.Threading;
using System.Threading.Tasks;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace Fixtures;

public sealed class OwnerThreadPlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Joined(e =>
        {
            var player = e.Player;

            // Owner callback: live access is expected here and must not be reported.
            _ = player.Health;
            _ = Players.List;

            Task.Run(() =>
            {
                _ = player.Health; // EXPECT: SLFDEV0002
                _ = Players.List; // EXPECT: SLFDEV0002
            });

            // Returning to the owner thread inside the offload is safe.
            Task.Run(() =>
            {
                TryPostToOwner(() =>
                {
                    _ = player.Health;
                });
            });

            var thread = new Thread(() =>
            {
                _ = Players.List.Count; // EXPECT: SLFDEV0002
            });
        });
    }
}
