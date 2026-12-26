using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>Captured observation of a real server toy: handle plus transform at capture time. The host does not report toy kind/shape/color/text back — those are write-only.</summary>
public readonly record struct AdminToySnapshot(EntityHandle Handle, Vector3 Position, Quaternion Rotation, Vector3 Scale)
{
    public uint NetId => Handle.Id;
    internal static AdminToySnapshot From(ToyStateNative raw) => new(raw.Handle,
        new(raw.PositionX, raw.PositionY, raw.PositionZ), new(raw.RotationX, raw.RotationY, raw.RotationZ, raw.RotationW),
        new(raw.ScaleX, raw.ScaleY, raw.ScaleZ));
}

/// <summary>
/// One real server toy by generational handle. Identity equality uses only the handle;
/// transform fields are the captured <see cref="Snapshot"/> — re-read with <see cref="TryRefresh"/>.
/// Not a per-client object.
/// </summary>
public readonly struct AdminToy : IEquatable<AdminToy>
{
    readonly AdminToySnapshot snapshot;
    internal AdminToy(AdminToySnapshot snapshot) => this.snapshot = snapshot;

    public AdminToySnapshot Snapshot => snapshot;
    public EntityHandle Handle => snapshot.Handle;
    public Vector3 Position => snapshot.Position;
    public Quaternion Rotation => snapshot.Rotation;
    public Vector3 Scale => snapshot.Scale;
    public uint NetId => snapshot.NetId;
    public bool IsAssigned => Handle.IsAssigned;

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

    /// <summary>Write-only primitive color; the host accepts it only on primitive toys.</summary>
    public bool TrySetPrimitiveColor(Vector4 color) => SlForgeGame.ColorToy(Handle, color);

    public void SetPrimitiveColor(Vector4 color)
    {
        if (!TrySetPrimitiveColor(color))
            throw new GameEntityUnavailableException($"Admin toy object {Handle} does not accept a primitive color");
    }

    /// <summary>Write-only text; the host accepts it only on text toys.</summary>
    public bool TrySetText(string text) => SlForgeGame.TextToy(Handle, text);

    public void SetText(string text)
    {
        if (!TrySetText(text))
            throw new GameEntityUnavailableException($"Admin toy object {Handle} does not accept text");
    }

    public bool Equals(AdminToy other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is AdminToy other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(AdminToy left, AdminToy right) => left.Equals(right);
    public static bool operator !=(AdminToy left, AdminToy right) => !left.Equals(right);
    public override string ToString() => $"AdminToy {Handle}";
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

    public static AdminToy Get(EntityHandle handle) =>
        TryGet(handle, out var toy) ? toy
        : throw new GameEntityUnavailableException($"Admin toy object {handle} is unavailable");

    /// <summary>Spawns a primitive and returns its handle and requested pose unless a fresh gameplay observation is available.</summary>
    public static bool TrySpawnPrimitive(PrimitiveSettings settings, out AdminToy toy)
    {
        bool ok = SlForgeGame.SpawnPrimitive(settings, out var obj);
        toy = ok ? new AdminToy(new AdminToySnapshot(obj.Handle, settings.Pose.Position, settings.Pose.Rotation, settings.Pose.Scale)) : default;
        if (ok && SlForgeGame.HasGameplayApiV1 && TryGet(obj.Handle, out var fresh))
            toy = fresh;
        return ok;
    }

    public static AdminToy SpawnPrimitive(PrimitiveSettings settings) =>
        TrySpawnPrimitive(settings, out var toy) ? toy
        : throw new GameEntityUnavailableException("Primitive admin toy could not be spawned");
}
