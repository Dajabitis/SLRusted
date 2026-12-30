using System.Numerics;

namespace SLForge.SDK.Features.Players;

/// <summary>Where a player looks from and to. Angles are in degrees, the pitch is positive up.</summary>
public readonly record struct PlayerView(Vector3 Position, float Yaw, float Pitch)
{
    public Vector3 Forward
    {
        get
        {
            var (sinYaw, cosYaw) = MathF.SinCos(float.DegreesToRadians(Yaw));
            var (sinPitch, cosPitch) = MathF.SinCos(float.DegreesToRadians(Pitch));
            return new(sinYaw * cosPitch, sinPitch, cosYaw * cosPitch);
        }
    }
}
