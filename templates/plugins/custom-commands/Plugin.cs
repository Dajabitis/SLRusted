using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

public sealed class {{ENTRY_TYPE}} : Plugin
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        // Immediate command: the handler may only return text, not touch live game state.
        Commands.RegisterPublic("echo", invocation =>
            invocation.Args.Count == 0 ? "Usage: echo <text>" : string.Join(" ", invocation.Args));

        // Permission-gated command with an alias. The broadcast needs live player
        // access, so queue it onto the owner and report admission, not delivery.
        Commands.RegisterAdmin("announce", AdminPermission.Broadcasting, invocation =>
        {
            string message = string.Join(" ", invocation.Args).Trim();
            if (message.Length == 0) return "Usage: announce <message>";

            return TryPostToOwner(() =>
            {
                foreach (var player in Player.List)
                    player.Broadcast(message);
                Log.Info($"Broadcast delivered to {Player.List.Count} player(s).");
            }) ? "Announcement queued." : "Announcement not queued.";
        }, "say");

        Log.Info("custom command templates registered");
    }

    public override void OnDisabled() => Log.Info("custom commands unregistered");
}
