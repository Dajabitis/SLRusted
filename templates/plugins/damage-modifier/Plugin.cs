using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

public sealed class {{ENTRY_TYPE}} : Plugin
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        // BeforeDamage is a synchronous, staged decision. A higher priority runs
        // first and ties keep registration order.
        Events.Player.Hurting(ev =>
        {
            // Preserve the -1 instant-kill sentinel and non-positive values.
            if (ev.IsInstantKill || ev.Damage <= 0) return;

            // Ordinary positive damage is halved. A throwing handler's mutations
            // (including any cancellation) are rolled back by the host.
            ev.Damage *= 0.5;
        }, priority: 10);
    }

    public override void OnDisabled() => Log.Info("damage modifier disabled");
}
