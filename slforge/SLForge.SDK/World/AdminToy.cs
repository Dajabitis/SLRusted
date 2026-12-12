using System.Numerics;

namespace SLForge.SDK;

/// <summary>
/// Observation of a real server toy: a generational handle plus the transform captured
/// when this value was created. Re-read with <see cref="TryRefresh"/> after other code
/// may have moved it. Not a per-client object.
/// </summary>
public readonly record struct AdminToy(EntityHandle Handle, Vector3 Position, Quaternion Rotation, Vector3 Scale)
{
    public uint NetId => Handle.Id;

    internal static AdminToy From(ToyStateNativeV1 raw) => new(raw.Handle,
        new(raw.PositionX, raw.PositionY, raw.PositionZ), new(raw.RotationX, raw.RotationY, raw.RotationZ, raw.RotationW),
        new(raw.ScaleX, raw.ScaleY, raw.ScaleZ));

    public bool Exists => TryRefresh(out _);

    public bool TryRefresh(out AdminToy fresh)
    {
        foreach (var candidate in AdminToys.List)
        {
            if (candidate.Handle == Handle)
            {
                fresh = candidate;
                return true;
            }
        }
        fresh = default;
        return false;
    }

    public AdminToy Refresh() => TryRefresh(out var fresh) ? fresh
        : throw new GameEntityUnavailableException($"Admin toy object {Handle} is unavailable");

    public bool TrySetTransform(ObjectPose pose) => SlForgeGame.TransformToy(Handle, pose);

    public void SetTransform(ObjectPose pose)
    {
        if (!TrySetTransform(pose))
            throw new GameEntityUnavailableException($"Admin toy object {Handle} is unavailable");
    }

    public bool TryDestroy() => SlForgeGame.DestroyToy(Handle);

    public void Destroy()
    {
        if (!TryDestroy())
            throw new GameEntityUnavailableException($"Admin toy object {Handle} is unavailable");
    }

    public bool TrySetPrimitiveColor(Vector4 color) => SlForgeGame.ColorToy(Handle, color);
    public bool TrySetText(string text) => SlForgeGame.TextToy(Handle, text);
}

public static class AdminToys
{
    /// <summary>All admin toys reported by the host at call time.</summary>
    public static IReadOnlyList<AdminToy> List => SlForgeGame.ReadToys();

    public static bool TryGet(EntityHandle handle, out AdminToy toy)
    {
        foreach (var candidate in List)
        {
            if (candidate.Handle == handle)
            {
                toy = candidate;
                return true;
            }
        }
        toy = default;
        return false;
    }

    public static bool TrySpawnPrimitive(PrimitiveSettings settings, out AdminToy toy)
    {
        bool ok = SlForgeGame.SpawnPrimitive(settings, out var obj);
        toy = ok ? new AdminToy(obj.Handle, settings.Pose.Position, settings.Pose.Rotation, settings.Pose.Scale) : default;
        if (ok && TryGet(obj.Handle, out var fresh))
            toy = fresh;
        return ok;
    }
}
