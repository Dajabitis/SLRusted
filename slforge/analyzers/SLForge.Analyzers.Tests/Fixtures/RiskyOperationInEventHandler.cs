using System;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using SLForge.SDK.Plugin;

namespace Fixtures;

public sealed class RiskyEventHandlerPlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Joined(e =>
        {
            File.Delete("slforge-analyzer-fixture.tmp"); // EXPECT: SLFDEV0006
            Process.Start("cmd.exe", "/c rem"); // EXPECT: SLFDEV0006
            Environment.Exit(0); // EXPECT: SLFDEV0006

            // Offloaded work and non-event callbacks are outside this rule.
            Task.Run(() => File.Delete("slforge-analyzer-offload.tmp"));
        });

        File.Delete("slforge-analyzer-outside.tmp");
        RunOnce(TimeSpan.FromSeconds(1), () =>
        {
            File.Delete("slforge-analyzer-owner-work.tmp");
        });
    }
}
