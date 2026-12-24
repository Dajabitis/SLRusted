using System;
using System.Threading;
using System.Threading.Tasks;
using SLForge.SDK.Plugin;

namespace Fixtures;

public sealed class BlockingCallbackPlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Joined(e =>
        {
            RunOnServerAsync(() => { }).Wait(); // EXPECT: SLFDEV0001
            var task = Task.FromResult(0);
            _ = task.Result; // EXPECT: SLFDEV0001
            Thread.Sleep(10); // EXPECT: SLFDEV0001
            Task.WaitAll(new[] { Task.CompletedTask }); // EXPECT: SLFDEV0001

            // Offloading the wait to the thread pool does not block the owner thread.
            Task.Run(() => Thread.Sleep(10));
        });

        RunEvery(TimeSpan.FromSeconds(1), () =>
        {
            Task.Run(() => { }).Wait(); // EXPECT: SLFDEV0001
        });
    }
}
