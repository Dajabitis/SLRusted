using System.Numerics;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SlForge.Examples.PooledMarker;

public sealed class PooledMarkerPlugin : Plugin
{
    static readonly TimeSpan Duration = TimeSpan.FromSeconds(5);
    MarkerSlot slot = null!;

    public override void OnEnabled()
    {
        slot = new MarkerSlot(RunOnce);
        Commands.Register("pooled-marker", command =>
        {
            if (command.Args.Count != 1 || command.Args[0] is not ("rent" or "return"))
                return "Usage: pooled-marker rent | return";
            var verb = command.Args[0];
            return TryPostForSender(command, caller => Act(caller, verb))
                ? "Marker work queued." : "Use this command as a player.";
        });
    }

    void Act(Player caller, string verb)
    {
        if (verb == "return")
        {
            if (slot.ReturnFor(caller)) caller.Broadcast("Marker returned.", 2);
            return;
        }

        // A small raised marker beside the caller; this is not aiming/raycast policy.
        var pose = new ObjectPose(caller.Position + new Vector3(1, 0.6f, 0),
            Quaternion.Identity, new Vector3(0.2f));
        if (!slot.TryRent(caller, pose, out var serial))
        {
            caller.Broadcast("No marker available.", 2);
            return;
        }
        try
        {
            if (slot.TryArm(serial, Duration)) return;
        }
        catch
        {
            slot.ReturnFor(caller);
            throw;
        }
        slot.ReturnFor(caller);
    }

    public override void OnDisabled() => slot?.Retire();
}
