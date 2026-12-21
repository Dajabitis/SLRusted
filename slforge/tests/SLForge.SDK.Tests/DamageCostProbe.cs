using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

// SDK-only damage dispatch probe: one registered plugin with n typed subscriptions.
public sealed class DamageCostProbe : Plugin
{
    public override void OnEnabled() { }

    public void Register(int n, bool facade)
    {
        for (int i = 0; i < n; ++i)
        {
            if (facade)
            {
                Events.Player.Hurting(static ev => { if (ev.Damage > 0) ev.Damage += 1; });
                continue;
            }
            Events.Player.Hurting(static ev => { if (ev.Damage > 0) ev.SetDamage(ev.Damage + 1); });
        }
    }
}
