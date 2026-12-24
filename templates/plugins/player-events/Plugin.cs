using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

public sealed class {{ENTRY_TYPE}} : Plugin
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        // Joined supplies a live player at the next safe owner-command phase.
        Events.Player.Joined(ev =>
        {
            var player = ev.Player;
            Log.Info($"joined: {player.Nickname}");
            player.Broadcast("Welcome to the server!");
        });

        // Informational notifications: cannot be cancelled and do not expose
        // staged mutations. Log the copied values only.
        Events.Player.Died(ev =>
            Log.Info($"died: kind={ev.Kind}, damage={ev.Damage}"));

        Events.Player.RoleChanged(ev =>
            Log.Info($"role changed: {ev.PreviousRole} -> {ev.NewRole}"));
    }

    public override void OnDisabled() => Log.Info("player event subscriptions released");
}
