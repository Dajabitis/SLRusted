using System.Numerics;

namespace SLForge.SDK.Features.Players;

/// <summary><c>HitboxType</c> values from the model data; unknown values stay castable.</summary>
public enum HitboxType
{
    Body = 0,
    Limb = 1,
    Headshot = 2,
}

/// <summary>
/// One hitbox of a player in world space at capture time (merged per
/// HitboxIdentity index). <see cref="Size"/> is the world-axis extents of the
/// rotated, scaled shape; <see cref="Yaw"/> on <see cref="PlayerHitboxes"/> is the
/// facing used for the pose. Static model pose — animated locomotion poses used
/// by shooting hitreg are not reflected here.
/// </summary>
public readonly record struct Hitbox(int Index, HitboxType Type, Vector3 Center, Vector3 Size)
{
    internal static Hitbox From(HitboxStateNative raw) => new(
        raw.Index, (HitboxType)raw.Kind,
        new(raw.CenterX, raw.CenterY, raw.CenterZ),
        new(raw.SizeX, raw.SizeY, raw.SizeZ));
}

/// <summary>All hitboxes of one player at capture time, plus facing and center of mass.</summary>
public readonly record struct PlayerHitboxes(
    IReadOnlyList<Hitbox> Boxes, Vector3 CenterOfMass, float YawDegrees);

/// <summary>Nearest player struck by a ray (world geometry caps the distance first).</summary>
public readonly record struct PlayerHit(
    EntityHandle PlayerHandle, HitboxType Hitbox, int Index, float Distance, Vector3 Point)
{
    /// <summary>Resolves the struck player generation; false when they already left.</summary>
    public bool TryGetPlayer(out Player player) => Players.TryGet(PlayerHandle, out player);
}

public static class PlayerHitboxExtensions
{
    /// <summary>Captures this player's hitboxes, center of mass and view yaw in one call each.</summary>
    public static bool TryGetHitboxes(this Player player, out PlayerHitboxes hitboxes)
    {
        try
        {
            if (!SlForgeGame.TryCenterOfMass(player.Handle, out var com))
            {
                hitboxes = default;
                return false;
            }
            var raw = SlForgeGame.ReadHitboxes(player.Handle);
            var boxes = new Hitbox[raw.Count];
            for (int i = 0; i < raw.Count; i++) boxes[i] = Hitbox.From(raw[i]);
            hitboxes = new PlayerHitboxes(boxes, new(com.PositionX, com.PositionY, com.PositionZ), com.Yaw);
            return true;
        }
        catch (GameEntityUnavailableException)
        {
            hitboxes = default;
            return false;
        }
    }

    public static PlayerHitboxes GetHitboxes(this Player player) =>
        player.TryGetHitboxes(out var hitboxes) ? hitboxes
        : throw new GameEntityUnavailableException($"Player {player.PlayerId} has no hitbox model");

    /// <summary>Approximate mass center (capsule midpoint) and view yaw; false when no model.</summary>
    public static bool TryGetCenterOfMass(this Player player, out Vector3 centerOfMass, out float yawDegrees)
    {
        bool ok = SlForgeGame.TryCenterOfMass(player.Handle, out var com);
        centerOfMass = ok ? new(com.PositionX, com.PositionY, com.PositionZ) : default;
        yawDegrees = ok ? com.Yaw : 0;
        return ok;
    }
}
