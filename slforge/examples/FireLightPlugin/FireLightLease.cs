using System.Numerics;
using SLForge.SDK.Features.Players;
using SLForge.SDK.World;

namespace SlForge.Examples.FireLight;

// A source example for one visibility policy, not a Unity Light component.
internal sealed class FireLightLease(ClientPointLight light, PointLightSettings original) : IDisposable
{
    ClientPointLight current = light;
    internal ClientPointLight Handle => current;

    internal static FireLightLease? TryCreate(Player viewer, PointLightSettings settings) =>
        viewer.ClientWorld.TrySpawnPointLight(settings, out var light) ? new(light, settings) : null;

    internal bool MoveAndFlicker(Vector3 position, Vector4 color, float phase)
    {
        if (!float.IsFinite(phase)) return false;
        // An authored waveform, not Unity Perlin-noise parity.
        var intensity = original.Intensity * (0.75f + 0.25f * MathF.Sin(phase));
        return current.TryUpdate(original with { Position = position, Color = color, Intensity = intensity });
    }

    public void Dispose()
    {
        var old = current;
        current = default;
        old.TryDestroy();
    }
}
