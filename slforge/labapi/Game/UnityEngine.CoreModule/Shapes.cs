namespace UnityEngine;

public enum PrimitiveType { Sphere, Capsule, Cylinder, Cube, Plane, Quad }
public enum LightType { Spot, Directional, Point, Area = 3, Rectangle = 3, Disc, Pyramid, Box, Tube }
public enum LightShape { Cone, Pyramid, Box }
public enum LightShadows { None, Hard, Soft }

/// <summary>A box along the axes.</summary>
public struct Bounds(Vector3 center, Vector3 size) : IEquatable<Bounds>
{
    private Vector3 _center = center, _extents = size * 0.5f;

    public Vector3 center { readonly get => _center; set => _center = value; }
    public Vector3 size { readonly get => _extents * 2f; set => _extents = value * 0.5f; }
    /// <summary>Half the size.</summary>
    public Vector3 extents { readonly get => _extents; set => _extents = value; }
    public Vector3 min { readonly get => _center - _extents; set => SetMinMax(value, max); }
    public Vector3 max { readonly get => _center + _extents; set => SetMinMax(min, value); }

    public void SetMinMax(Vector3 min, Vector3 max) => (_center, _extents) = ((min + max) * 0.5f, (max - min) * 0.5f);

    public void Encapsulate(Vector3 point) => SetMinMax(Least(min, point), Most(max, point));
    public void Encapsulate(Bounds bounds)
    {
        Encapsulate(bounds.min);
        Encapsulate(bounds.max);
    }
    public void Expand(float amount) => _extents += new Vector3(amount, amount, amount) * 0.5f;
    public void Expand(Vector3 amount) => _extents += amount * 0.5f;

    public readonly bool Contains(Vector3 point) => ClosestPoint(point) == point;
    public readonly bool Intersects(Bounds bounds) =>
        min.x <= bounds.max.x && max.x >= bounds.min.x && min.y <= bounds.max.y && max.y >= bounds.min.y
        && min.z <= bounds.max.z && max.z >= bounds.min.z;
    public readonly Vector3 ClosestPoint(Vector3 point) => Most(min, Least(max, point));
    public readonly float SqrDistance(Vector3 point) => (ClosestPoint(point) - point).sqrMagnitude;

    private static Vector3 Least(Vector3 a, Vector3 b) => new(Math.Min(a.x, b.x), Math.Min(a.y, b.y), Math.Min(a.z, b.z));
    private static Vector3 Most(Vector3 a, Vector3 b) => new(Math.Max(a.x, b.x), Math.Max(a.y, b.y), Math.Max(a.z, b.z));

    public readonly bool Equals(Bounds other) => _center.Equals(other._center) && _extents.Equals(other._extents);
    public override readonly bool Equals(object? obj) => obj is Bounds other && Equals(other);
    public override readonly int GetHashCode() => HashCode.Combine(_center, _extents);
    public static bool operator ==(Bounds left, Bounds right) => left.Equals(right);
    public static bool operator !=(Bounds left, Bounds right) => !(left == right);
    public override readonly string ToString() => $"Center: {_center}, Extents: {_extents}";
}
