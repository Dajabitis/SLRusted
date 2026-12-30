using System.Numerics;
using SLForge.SDK.Features.Players;

namespace SLForge.SDK.World;

/// <summary>One world-geometry raycast result. Layer/group are the raw collider classification.</summary>
public readonly record struct RaycastHit(Vector3 Point, Vector3 Normal, float Distance, int Layer, uint Group)
{
    internal static RaycastHit From(RaycastHitNative raw) => new(
        new(raw.PositionX, raw.PositionY, raw.PositionZ),
        new(raw.NormalX, raw.NormalY, raw.NormalZ),
        raw.Distance, raw.Layer, raw.Group);
}

/// <summary>
/// Physics queries against world geometry (map colliders only — no hitboxes,
/// entities or items). Direction need not be normalized; distance is measured
/// along its unit direction. Mask selects collider layers (0 = default solid set
/// used by gameplay queries is chosen by the host for mask 0xFFFF_FFFF-shaped
/// values only as raw bits — pass layer bits to filter).
/// </summary>
public static class Physics
{
    public static bool TryRaycast(Vector3 origin, Vector3 direction, float maxDistance, out RaycastHit hit, uint mask = uint.MaxValue)
    {
        bool ok = SlForgeGame.Raycast(origin, direction, maxDistance, mask, out var raw);
        hit = ok ? RaycastHit.From(raw) : default;
        return ok;
    }

    public static RaycastHit? Raycast(Vector3 origin, Vector3 direction, float maxDistance, uint mask = uint.MaxValue) =>
        TryRaycast(origin, direction, maxDistance, out var hit, mask) ? hit : null;

    /// <summary>
    /// As <see cref="TryRaycast"/>, but pickups and grenades are in the way too, and it tells what was met.
    /// Players are never met.
    /// </summary>
    public static bool TryAim(Vector3 origin, Vector3 direction, float maxDistance, out AimHit hit, uint mask = uint.MaxValue) =>
        SlForgeGame.TryAim(origin, direction, maxDistance, mask, out hit);

    /// <summary>
    /// Nearest player hitbox along the ray, using the same model/pose path as
    /// shooting hitreg and capped by world geometry. Direction need not be normalized.
    /// </summary>
    public static bool TryRaycastPlayers(Vector3 origin, Vector3 direction, float maxDistance, out PlayerHit hit,
        Player? exclude = null)
    {
        bool ok = SlForgeGame.RaycastPlayers(origin, direction, maxDistance, exclude?.Handle ?? default, out var raw);
        hit = ok ? new PlayerHit(raw.Handle, (HitboxType)raw.Kind, raw.Index, raw.Distance,
            new(raw.PositionX, raw.PositionY, raw.PositionZ)) : default;
        return ok;
    }

    public static PlayerHit? RaycastPlayers(Vector3 origin, Vector3 direction, float maxDistance, Player? exclude = null) =>
        TryRaycastPlayers(origin, direction, maxDistance, out var hit, exclude) ? hit : null;
}
