using System.Numerics;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SlForge.Examples.OwnedSceneProp;

public sealed class OwnedScenePropPlugin : Plugin
{
    // This state belongs to one scene, not to the whole plugin generation.
    sealed class Scene
    {
        internal AdminToy? Prop;
    }

    Scene? scene;

    public override void OnEnabled()
    {
        scene = new Scene();
        // These are informational callbacks; they must not touch the live World API.
        // Invalidate queued requests before scene replacement, not at the first new-scene drain.
        Events.Server.RoundRestartRequested(_ => scene = null);
        Events.Server.RoundRestarted(_ => scene = new Scene());
        Commands.RegisterAdmin("owned-scene-prop", AdminPermission.FacilityManagement, HandleCommand);
    }

    string HandleCommand(PluginCommandContext command)
    {
        if (command.SenderKind != CommandSenderKind.RemoteAdmin)
            return "Use this command from Remote Admin as a player.";
        if (command.Args.Count != 1 || command.Args[0] is not ("place" or "remove"))
            return "Usage: owned-scene-prop place | remove";
        if (scene is not { } submittedScene)
            return "The facility is changing. Try again after the reload.";

        bool remove = command.Args[0] == "remove";
        return TryPostForSender(command, caller =>
        {
            // The helper re-resolves the sender's life. Also check this request's scene.
            if (!ReferenceEquals(scene, submittedScene)) return;
            if (remove) Remove(submittedScene);
            else Place(submittedScene, caller);
        }) ? "Prop request queued; see the plugin log for its result." : "Prop request was not queued.";
    }

    void Place(Scene current, Player caller)
    {
        if (current.Prop.HasValue || !caller.IsAlive)
        {
            Log.Info("Place skipped: a prop is already tracked or the caller is not alive.");
            return;
        }

        var pose = new ObjectPose(caller.Position + new Vector3(0.75f, 0.6f, 0),
            Quaternion.Identity, new Vector3(0.25f));
        var settings = new PrimitiveSettings(PrimitiveShape.Cube, pose,
            new Vector4(0.15f, 0.7f, 0.9f, 1f), PrimitiveFlags.Visible);

        if (!AdminToys.TrySpawnPrimitive(settings, out var prop))
        {
            Log.Warn("The host did not spawn the prop.");
            return;
        }
        current.Prop = prop;
        Log.Info("Placed the scene prop.");
    }

    void Remove(Scene current)
    {
        if (current.Prop is not { } prop) return;
        if (!prop.TryDestroy())
        {
            // A refusal is not proof of deletion. Don't retarget or spawn a second prop.
            Log.Warn("Prop removal was not confirmed; scene replacement or plugin reload clears the slot.");
            return;
        }
        current.Prop = null;
        Log.Info("Removed the scene prop.");
    }

    public override void OnDisabled()
    {
        scene = null;
        // The host has stopped our owner queue and will destroy tracked toys after this hook.
    }
}
