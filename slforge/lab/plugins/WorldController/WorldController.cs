using System.Globalization;
using System.Numerics;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SLForge.Lab.WorldController;

public sealed class WorldControllerConfig
{
    public float MarkerSize { get; set; } = 0.25f;
    public float MarkerRed { get; set; } = 0.95f;
    public float MarkerGreen { get; set; } = 0.35f;
    public float MarkerBlue { get; set; } = 0.15f;
    public float MarkerAlpha { get; set; } = 1f;
}

/// <summary>
/// Lab participant covering scene-owned admin-toy creation and removal, round
/// scene replacement, and plugin unload cleanup. Placement uses explicit world
/// coordinates so the scenario can run from the server console.
/// </summary>
public sealed class WorldController : Plugin<WorldControllerConfig>
{
    private sealed class Scene
    {
        internal AdminToy? Marker;
    }

    private Scene? scene;
    private int placed;
    private int removed;

    protected override void OnPluginEnabled()
    {
        scene = new Scene();
        // Informational callbacks must not touch the live World API. Invalidate
        // earlier queued requests at the scene boundary, not at the next drain.
        Events.Server.RoundRestartRequested(_ => scene = null);
        Events.Server.RoundRestarted(_ => scene = new Scene());
        Commands.RegisterAdmin("lab-world", AdminPermission.FacilityManagement, OnWorldCommand);
        Log.Info("lab.world-controller enabled");
    }

    protected override void OnPluginDisabled()
    {
        scene = null;
        Log.Info($"lab.world-controller disabled; placed={placed} removed={removed}");
        // The host destroys tracked toys after this hook; no live World API calls here.
    }

    private string OnWorldCommand(PluginCommandContext command)
    {
        if (command.Args.Count < 2 || command.Args[0] != "marker")
            return "usage: lab-world marker place <x> <y> <z> | remove | status";

        if (scene is not { } submittedScene)
            return "the facility is changing; try again after the restart";

        switch (command.Args[1])
        {
            case "place":
                if (command.Args.Count != 5)
                    return "usage: lab-world marker place <x> <y> <z>";
                if (!TryParseCoordinate(command.Args[2], out float x) ||
                    !TryParseCoordinate(command.Args[3], out float y) ||
                    !TryParseCoordinate(command.Args[4], out float z))
                    return "coordinates must be finite numbers in [-10000, 10000]";
                bool placeQueued = TryPostToOwner(() =>
                {
                    if (!ReferenceEquals(scene, submittedScene))
                    {
                        Log.Info("lab.world-controller place skipped: scene changed before the owner drain.");
                        return;
                    }
                    Place(submittedScene, new Vector3(x, y, z));
                });
                return placeQueued ? "lab-world place queued" : "lab-world place queue rejected";

            case "remove":
                if (command.Args.Count != 2)
                    return "usage: lab-world marker remove";
                bool removeQueued = TryPostToOwner(() =>
                {
                    if (!ReferenceEquals(scene, submittedScene))
                    {
                        Log.Info("lab.world-controller remove skipped: scene changed before the owner drain.");
                        return;
                    }
                    Remove(submittedScene);
                });
                return removeQueued ? "lab-world remove queued" : "lab-world remove queue rejected";

            case "status":
                bool statusQueued = TryPostToOwner(() =>
                {
                    bool currentScene = ReferenceEquals(scene, submittedScene);
                    bool hasMarker = currentScene && submittedScene.Marker.HasValue;
                    Log.Info($"lab.world-controller status marker={hasMarker} placed={placed} removed={removed}");
                });
                return statusQueued ? "lab-world status queued" : "lab-world status queue rejected";

            default:
                return "usage: lab-world marker place <x> <y> <z> | remove | status";
        }
    }

    private void Place(Scene current, Vector3 position)
    {
        if (current.Marker.HasValue)
        {
            Log.Info("lab.world-controller place skipped: a marker is already tracked.");
            return;
        }

        float size = Config.MarkerSize > 0 ? Config.MarkerSize : 0.25f;
        var pose = new ObjectPose(position, Quaternion.Identity, new Vector3(size));
        var color = new Vector4(Config.MarkerRed, Config.MarkerGreen, Config.MarkerBlue, Config.MarkerAlpha);
        var settings = new PrimitiveSettings(PrimitiveShape.Cube, pose, color, PrimitiveFlags.Visible);
        if (!AdminToys.TrySpawnPrimitive(settings, out AdminToy marker))
        {
            Log.Warn("lab.world-controller: host did not spawn the marker.");
            return;
        }

        current.Marker = marker;
        placed++;
        Log.Info($"lab.world-controller placed marker at ({position.X:0.##}, {position.Y:0.##}, {position.Z:0.##}).");
    }

    private void Remove(Scene current)
    {
        if (current.Marker is not { } marker) return;
        if (!marker.TryDestroy())
        {
            // A refusal is not proof of deletion. Keep tracking until scene replacement or unload.
            Log.Warn("lab.world-controller: marker removal was not confirmed.");
            return;
        }

        current.Marker = null;
        removed++;
        Log.Info("lab.world-controller removed marker.");
    }

    private static bool TryParseCoordinate(string text, out float value)
        => float.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out value)
           && float.IsFinite(value) && value is >= -10000f and <= 10000f;
}
