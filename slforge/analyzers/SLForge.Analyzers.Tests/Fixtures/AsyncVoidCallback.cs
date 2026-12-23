using System;
using System.Threading.Tasks;
using SLForge.SDK.Plugin;

namespace Fixtures;

public sealed class AsyncCallbackPlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Joined(async e => // EXPECT: SLFDEV0007
        {
            await Task.Delay(1);
        });

        // Func<Task> overload: correctly async, not async void.
        RunOnServerAsync(async () =>
        {
            await Task.Delay(1);
        });

        RunEvery(TimeSpan.FromSeconds(1), async () => // EXPECT: SLFDEV0007
        {
            await Task.Delay(1);
        });

        // Assigning an async lambda to a local delegate is outside the callback rule.
        Action notACallback = async () => await Task.Delay(1);
    }
}
