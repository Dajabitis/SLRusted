using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>A dynamic, shadowless point light for one viewer. Range is the illumination
/// radius (metres), not an observer radius. Colors are RGBA in [0,1].</summary>
public readonly record struct PointLightSettings(Vector3 Position, Vector4 Color, float Intensity, float Range);

/// <summary>One scope-owned private light, not a network object or a physics body.
/// Disconnect, scene replacement or plugin retirement invalidates it. A default
/// or foreign handle cannot create or retarget a visual.</summary>
public readonly struct ClientPointLight
{
    readonly PrivatePointLightNative id;
    internal ClientPointLight(PrivatePointLightNative id) => this.id = id;

    /// <summary>This handle was assigned; it does not imply the light still exists.</summary>
    public bool IsAssigned => id.NetId != 0;

    /// <summary>Atomically apply all four fields. Stale viewer lives and foreign scopes return false.</summary>
    public bool TryUpdate(PointLightSettings settings) => SlForgeGame.TryUpdatePrivatePointLight(id, settings);

    /// <summary>Retire this exact light only. False after retirement or outside the owning scope.</summary>
    public bool TryDestroy() => SlForgeGame.TryDestroyPrivatePointLight(id);
}
