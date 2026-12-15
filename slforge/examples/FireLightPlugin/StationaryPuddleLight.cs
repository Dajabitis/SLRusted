using System.Numerics;
using SLForge.SDK.Features.Players;
using SLForge.SDK.World;

namespace SlForge.Examples.FireLight;

internal enum PuddleLightStart
{
    Started,
    StartedEmpty,
    StartedPartial,
    AlreadyActive,
    Unsupported,
    InvalidAnchor,
    AudienceLimit,
    SpawnRejected
}

// An owner-side port of one stationary PuddleFire light, not an engine audience service.
internal sealed class StationaryPuddleLight : IDisposable
{
    const int MaxAudience = 4;
    const float DeliveryRadius = 70f;
    const float BaseIntensity = 3.5f;
    readonly ClientPointLight[] copies = new ClientPointLight[MaxAudience];
    PointLightSettings initial;
    bool active;

    internal int LogicalRents => active ? 1 : 0;
    internal int Copies { get; private set; }

    internal PuddleLightStart TryStart(Vector3 puddlePosition)
    {
        if (active) return PuddleLightStart.AlreadyActive;
        if (!Movement.SupportsEffectiveViewPosition || !ClientWorld.SupportsPrivatePointLights)
            return PuddleLightStart.Unsupported;

        var position = puddlePosition + Vector3.UnitY * 0.4f;
        if (!ValidCoordinate(position.X) || !ValidCoordinate(position.Y) || !ValidCoordinate(position.Z))
            return PuddleLightStart.InvalidAnchor;
        var viewers = new List<Player>(MaxAudience);
        foreach (var player in Players.List)
        {
            if (!player.Movement.TryGetEffectiveViewPosition(out var anchor) ||
                !(Vector3.DistanceSquared(anchor, position) <= DeliveryRadius * DeliveryRadius))
                continue;
            if (viewers.Count == MaxAudience) return PuddleLightStart.AudienceLimit;
            viewers.Add(player);
        }

        initial = new(position, new(1f, 0.45f, 0.1f, 1f), BaseIntensity, 6f);
        active = true;
        try
        {
            foreach (var viewer in viewers)
                if (viewer.ClientWorld.TrySpawnPointLight(initial, out var light))
                    copies[Copies++] = light;
        }
        catch
        {
            Dispose();
            throw;
        }

        // Like one hidden source light with no observers, an empty audience can still
        // own one logical lease. Admission failure when there WERE viewers is different.
        if (viewers.Count == 0) return PuddleLightStart.StartedEmpty;
        if (Copies == 0)
        {
            Dispose();
            return PuddleLightStart.SpawnRejected;
        }
        return Copies == viewers.Count ? PuddleLightStart.Started : PuddleLightStart.StartedPartial;
    }

    // Only the source mapping of a supplied normalized sample, not Unity Perlin,
    // a timer, or a spatial reconciliation. Keep the original transform fixed.
    internal int ApplyFlickerSample(float noiseSample)
    {
        if (!active || !(noiseSample is >= 0f and <= 1f)) return 0;
        var state = initial with { Intensity = BaseIntensity * (0.65f + noiseSample * 0.7f) };
        int updated = 0;
        for (int i = 0; i < Copies; i++)
            if (copies[i].TryUpdate(state)) updated++;
        return updated;
    }

    public void Dispose()
    {
        if (!active) return;
        active = false;
        int n = Copies;
        Copies = 0;
        for (int i = 0; i < n; i++)
        {
            var light = copies[i];
            copies[i] = default;
            // A disconnected recipient or an already revoked owner needs no retry.
            light.TryDestroy();
        }
    }

    static bool ValidCoordinate(float value) => value is >= -100_000f and <= 100_000f;
}
