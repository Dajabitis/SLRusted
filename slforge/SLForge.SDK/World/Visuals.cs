using System.Numerics;
using SLForge.SDK.Features.Players;

namespace SLForge.SDK.World;

/// <summary>
/// Client-visual primitives: shown to exactly one player, with no server physics
/// body. This is the visual-only mode; pair it with <see cref="PhysicsBodies"/> or a
/// combined primitive toy when collision is also wanted. Spawns made during a plugin
/// callback are tracked and destroyed on unload; spawns outside one stay manual.
/// </summary>
public static class Visuals
{
    public static bool TryCreatePrimitive(Player recipient, PrimitiveShape shape, ObjectPose pose, Vector4 color, out ClientVisual visual) =>
        recipient.ClientWorld.TrySpawnPrimitive(shape, pose, color, out visual);

    public static ClientVisual CreatePrimitive(Player recipient, PrimitiveShape shape, ObjectPose pose, Vector4 color) =>
        TryCreatePrimitive(recipient, shape, pose, color, out var visual) ? visual
        : throw new GameEntityUnavailableException("Private visual could not be spawned");

    /// <summary>Spawns many private primitives for one recipient in one call (the
    /// per-object spawn in order; failures and invalid specs are skipped and not
    /// returned — flags are forced to <see cref="PrimitiveFlags.Visible"/>).</summary>
    public static IReadOnlyList<ClientVisual> CreatePrimitivesBatch(Player recipient, IEnumerable<PrimitiveSettings> specs)
    {
        var created = new List<ClientVisual>();
        foreach (var spec in specs)
        {
            if (!Valid(spec)) continue;
            if (recipient.ClientWorld.TrySpawnPrimitive(spec.Shape, spec.Pose, spec.Color, out var visual))
                created.Add(visual);
        }
        return created;
    }

    static bool Valid(PrimitiveSettings spec) =>
        float.IsFinite(spec.Pose.Position.X) && float.IsFinite(spec.Pose.Position.Y) && float.IsFinite(spec.Pose.Position.Z)
        && float.IsFinite(spec.Pose.Scale.X) && float.IsFinite(spec.Pose.Scale.Y) && float.IsFinite(spec.Pose.Scale.Z)
        && float.IsFinite(spec.Pose.Rotation.X) && float.IsFinite(spec.Pose.Rotation.Y)
        && float.IsFinite(spec.Pose.Rotation.Z) && float.IsFinite(spec.Pose.Rotation.W)
        && spec.Pose.Rotation.LengthSquared() > 0
        && float.IsFinite(spec.Color.X) && float.IsFinite(spec.Color.Y)
        && float.IsFinite(spec.Color.Z) && float.IsFinite(spec.Color.W);
}
