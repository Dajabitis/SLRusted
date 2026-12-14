using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

public sealed class DamageModifier : Plugin
{
    public override void OnEnabled() => Events.Player.Hurting(ev =>
    {
        if (ev.Damage == 99)
            ev.IsAllowed = false;
        else if (ev.Damage > 0 && ev.Player.Role.Type == RoleTypeId.Scientist)
            ev.Damage *= 0.5;
    });

    public override void OnDisabled() { }
}
