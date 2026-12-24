using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

public sealed class {{ENTRY_TYPE}} : Plugin
{
    private IDisposable? heartbeat;
    private IDisposable? welcome;

    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        // One-shot deferred work: runs once on the owner queue if this
        // generation is still alive when the delay elapses.
        welcome = RunOnce(TimeSpan.FromSeconds(5), () =>
        {
            foreach (var player in Player.List)
                player.Broadcast("The server is ready!");
        });

        // Repeating deferred work. It starts its next delay only after the
        // previous callback completes, so slow callbacks do not stack up.
        heartbeat = RunEvery(TimeSpan.FromSeconds(30), () =>
        {
            Log.Info($"heartbeat: {Player.List.Count} player(s) online");
        });
    }

    public override void OnDisabled()
    {
        // The lifetime would release these too. Disposing explicitly documents
        // ownership and prevents a callback that is already queued from running.
        welcome?.Dispose();
        heartbeat?.Dispose();
        welcome = null;
        heartbeat = null;
        Log.Info("scheduled tasks cancelled");
    }
}
