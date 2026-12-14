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
    /// per-object spawn in order; failures are skipped and not returned).</summary>
    public static IReadOnlyList<ClientVisual> CreatePrimitivesBatch(Player recipient, IEnumerable<PrimitiveSettings> specs)
    {
        var created = new List<ClientVisual>();
        foreach (var spec in specs)
        {
            if (recipient.ClientWorld.TrySpawnPrimitive(spec.Shape, spec.Pose, spec.Color, out var visual))
                created.Add(visual);
        }
        return created;
    }
}
