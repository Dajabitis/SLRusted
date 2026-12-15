using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SlForge.Examples.FireLight;

// Budget and viewer selection belong to the plugin: this example allows one light,
// shown only to the same living caller. No ambient observer or timer service.
public sealed class FireLightPlugin : Plugin
{
    FireLightLease? light;
    PlayerIncarnationIdentity viewer;

    public override void OnEnabled() => Commands.Register("fire-light", command =>
    {
        if (command.Args.Count != 1 || command.Args[0] is not ("start" or "move" or "stop"))
            return "Usage: fire-light start | move | stop";
        if (!ClientWorld.SupportsPrivatePointLights) return "Private point lights are unsupported on this host.";
        var operation = command.Args[0];
        return TryPostForSender(command, caller => Act(caller, operation))
            ? "Light work queued." : "Use this command as a player.";
    });

    void Act(Player player, string operation)
    {
        if (!PlayerIncarnationIdentity.TryCapture(player, out var who) || !who.IsComplete) return;
        if (light is not null && !viewer.TryResolve(out _))
        {
            light.Dispose();
            light = null;
        }
        var position = player.Position + Vector3.UnitY;
        if (operation == "start" && light is null && player.IsAlive)
        {
            light = FireLightLease.TryCreate(player, new(position, new(1f, 0.625f, 0.25f, 1f), 3f, 6f));
            if (light is not null) viewer = who;
            return;
        }
        if (viewer != who || light is null) return;
        if (operation == "move")
            light.MoveAndFlicker(position + Vector3.UnitX, new(1f, 0.5f, 0.125f, 1f), 0);
        else if (operation == "stop")
        {
            light.Dispose();
            light = null;
        }
    }

    public override void OnDisabled()
    {
        light?.Dispose();
        light = null;
    }
}
