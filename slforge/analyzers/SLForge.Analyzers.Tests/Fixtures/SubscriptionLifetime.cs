using System;
using SLForge.SDK.Plugin;

namespace Fixtures;

public sealed class SubscriptionLifetimePlugin : Plugin
{
    public override void OnEnabled()
    {
        // Normal one-time registration: no diagnostic, even though the IDisposable is discarded.
        Events.Player.Added(e => { });

        Events.Player.Joined(e =>
        {
            Events.Server.RoundStarted(ev => { }); // EXPECT: SLFDEV0004
        });

        for (var i = 0; i < 2; i++)
        {
            Events.Server.RoundEnded(ev => { }); // EXPECT: SLFDEV0004
        }
    }

    public override void OnDisabled()
    {
        foreach (var ignored in Array.Empty<int>())
        {
            Events.Player.Leaving(e => { }); // EXPECT: SLFDEV0004
        }
    }
}
