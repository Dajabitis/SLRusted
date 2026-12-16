using System.Numerics;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    internal static bool Raycast(Vector3 origin, Vector3 direction, float maxDistance, uint mask, out RaycastHitNative hit)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(origin.X) || !float.IsFinite(origin.Y) || !float.IsFinite(origin.Z) ||
            !float.IsFinite(direction.X) || !float.IsFinite(direction.Y) || !float.IsFinite(direction.Z) ||
            !float.IsFinite(maxDistance) || maxDistance < 0 || maxDistance > 4096)
        {
            throw new ArgumentOutOfRangeException(nameof(maxDistance));
        }
        if (direction.LengthSquared() == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(direction));
        }
        var result = default(RaycastHitNative);
        bool ok = Accepted(gameplayApi.Raycast(Api.Ctx, origin.X, origin.Y, origin.Z,
            direction.X, direction.Y, direction.Z, maxDistance, mask, &result));
        hit = result;
        return ok && hit.Hit != 0;
    }

    internal static IReadOnlyList<HitboxStateNative> ReadHitboxes(EntityHandle h)
    {
        EnsureGameplayApi();
        var raw = ReadBuffer<HitboxStateNative>((p, n, c) => gameplayApi.Hitboxes(Api.Ctx, h, p, n, c), MaxPlayerEntries);
        return Array.AsReadOnly(raw);
    }

    internal static bool TryCenterOfMass(EntityHandle h, out CenterOfMassNative result)
    {
        EnsureGameplayApi();
        result = default;
        var raw = default(CenterOfMassNative);
        bool ok = Accepted(gameplayApi.CenterOfMass(Api.Ctx, h, &raw));
        result = raw;
        return ok;
    }

    internal static bool RaycastPlayers(Vector3 origin, Vector3 direction, float maxDistance, EntityHandle exclude, out PlayerHitNative hit)
    {
        EnsureGameplayApi();
        if (!float.IsFinite(origin.X) || !float.IsFinite(origin.Y) || !float.IsFinite(origin.Z) ||
            !float.IsFinite(direction.X) || !float.IsFinite(direction.Y) || !float.IsFinite(direction.Z) ||
            !float.IsFinite(maxDistance) || maxDistance < 0 || maxDistance > 4096)
        {
            throw new ArgumentOutOfRangeException(nameof(maxDistance));
        }
        if (direction.LengthSquared() == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(direction));
        }
        var result = default(PlayerHitNative);
        bool ok = Accepted(gameplayApi.RaycastPlayers(Api.Ctx, origin.X, origin.Y, origin.Z,
            direction.X, direction.Y, direction.Z, maxDistance, exclude, &result));
        hit = result;
        return ok && hit.Hit != 0;
    }
}
