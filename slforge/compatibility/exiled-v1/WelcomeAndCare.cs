// An original two-handler example. Compile the same methods against either
// the owner's legacy references (compile only) or the real SLForge SDK.
#if EXILED_REFERENCE
using Exiled.API.Features;
using Exiled.API.Interfaces;
using Exiled.Events.EventArgs.Player;
using PlayerRoles;
using PlayerEvents = Exiled.Events.Handlers.Player;
#else
using SLForge.Compatibility.Exiled.V1;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;
using ItemType = SLForge.SDK.Features.Items.ItemTypeId;
#endif

namespace ExiledSourcePort;

#if EXILED_REFERENCE
public sealed class Config : IConfig
{
    public bool IsEnabled { get; set; } = true;
    public bool Debug { get; set; }
}

public sealed class WelcomeAndCare : Plugin<Config>
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        PlayerEvents.Joined += OnJoined;
        PlayerEvents.Hurting += OnHurting;
    }

    public override void OnDisabled()
    {
        PlayerEvents.Joined -= OnJoined;
        PlayerEvents.Hurting -= OnHurting;
        base.OnDisabled();
    }
#else
public sealed class WelcomeAndCare : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Joined(e => OnJoined(new JoinedEventArgs(e)));
        Events.Player.Hurting(e => OnHurting(new HurtingEventArgs(e)));
    }

    // Subscriptions are scoped to this plugin generation by SLForge.
    public override void OnDisabled() { }
#endif

    static void OnJoined(JoinedEventArgs ev)
    {
        ev.Player.Broadcast(5, "Welcome!");
        if (ev.Player.IsAlive) ev.Player.AddItem(ItemType.Medkit);
    }

    static void OnHurting(HurtingEventArgs ev)
    {
        if (!ev.IsAllowed || ev.IsInstantKill || ev.Amount <= 0f) return;
        if (ev.Amount == 99f)
            ev.IsAllowed = false;
        else if (ev.Player.Role.Type == RoleTypeId.Scientist)
            ev.Amount *= 0.5f;
    }
}
