using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;

public sealed class WelcomePlugin : Plugin
{
    public override void OnEnabled() => Events.Player.Joined(Welcome);

    static void Welcome(PlayerJoinedEvent ev)
    {
        ev.Player.Broadcast("Welcome!", 5);
        if (ev.Player.IsAlive) ev.Player.Inventory.Add(ItemTypeId.Medkit);
    }

    public override void OnDisabled() { }
}
