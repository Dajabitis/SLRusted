using System.Diagnostics;

namespace UnityEngine;

public struct Vector2(float x, float y) : IEquatable<Vector2>
{
    public float x = x, y = y;
    public readonly bool Equals(Vector2 other) => x == other.x && y == other.y;
    public override readonly bool Equals(object? other) => other is Vector2 value && Equals(value);
    public override readonly int GetHashCode() => HashCode.Combine(x, y);
}

public struct Vector3(float x, float y, float z) : IEquatable<Vector3>
{
    public float x = x, y = y, z = z;

    public Vector3(float x, float y) : this(x, y, 0) { }

    public static Vector3 zero => default;
    public static Vector3 one => new(1, 1, 1);
    public static Vector3 up => new(0, 1, 0);
    public static Vector3 down => new(0, -1, 0);
    public static Vector3 forward => new(0, 0, 1);
    public static Vector3 right => new(1, 0, 0);

    public readonly float sqrMagnitude => x * x + y * y + z * z;
    public readonly float magnitude => MathF.Sqrt(sqrMagnitude);

    public static float Distance(Vector3 a, Vector3 b) => (a - b).magnitude;
    public static float Dot(Vector3 a, Vector3 b) => a.x * b.x + a.y * b.y + a.z * b.z;

    public static Vector3 operator +(Vector3 a, Vector3 b) => new(a.x + b.x, a.y + b.y, a.z + b.z);
    public static Vector3 operator -(Vector3 a, Vector3 b) => new(a.x - b.x, a.y - b.y, a.z - b.z);
    public static Vector3 operator -(Vector3 a) => new(-a.x, -a.y, -a.z);
    public static Vector3 operator *(Vector3 a, float d) => new(a.x * d, a.y * d, a.z * d);
    public static Vector3 operator *(float d, Vector3 a) => a * d;
    public static Vector3 operator /(Vector3 a, float d) => new(a.x / d, a.y / d, a.z / d);

    // Unity calls vectors equal when they are nearly so.
    public static bool operator ==(Vector3 a, Vector3 b) => (a - b).sqrMagnitude < 9.99999944e-11f;
    public static bool operator !=(Vector3 a, Vector3 b) => !(a == b);
    public readonly bool Equals(Vector3 other) => x == other.x && y == other.y && z == other.z;
    public override readonly bool Equals(object? other) => other is Vector3 value && Equals(value);
    public override readonly int GetHashCode() => HashCode.Combine(x, y, z);
    public override readonly string ToString() => FormattableString.Invariant($"({x:F2}, {y:F2}, {z:F2})");
}

public struct Vector4(float x, float y, float z, float w)
{
    public float x = x, y = y, z = z, w = w;
}

public struct Quaternion(float x, float y, float z, float w)
{
    public float x = x, y = y, z = z, w = w;
    public static Quaternion identity => new(0, 0, 0, 1);
}

public struct Color(float r, float g, float b, float a) : IEquatable<Color>
{
    public float r = r, g = g, b = b, a = a;
    public Color(float r, float g, float b) : this(r, g, b, 1) { }

    public static Color red => new(1, 0, 0);
    public static Color green => new(0, 1, 0);
    public static Color blue => new(0, 0, 1);
    public static Color white => new(1, 1, 1);
    public static Color black => new(0, 0, 0);
    public static Color yellow => new(1, 0.92156863f, 0.015686275f);
    public static Color cyan => new(0, 1, 1);
    public static Color magenta => new(1, 0, 1);
    public static Color gray => new(0.5f, 0.5f, 0.5f);
    public static Color grey => gray;
    public static Color clear => default;

    // Unity calls colors equal when they are nearly so.
    public static bool operator ==(Color lhs, Color rhs)
    {
        var (r, g, b, a) = (lhs.r - rhs.r, lhs.g - rhs.g, lhs.b - rhs.b, lhs.a - rhs.a);
        return r * r + g * g + b * b + a * a < 9.99999944e-11f;
    }
    public static bool operator !=(Color lhs, Color rhs) => !(lhs == rhs);
    public readonly bool Equals(Color other) => r == other.r && g == other.g && b == other.b && a == other.a;
    public override readonly bool Equals(object? other) => other is Color color && Equals(color);
    public override readonly int GetHashCode() => HashCode.Combine(r, g, b, a);
}

public struct Color32(byte r, byte g, byte b, byte a)
{
    public byte r = r, g = g, b = b, a = a;
}

public static class Mathf
{
    public static float Sqrt(float f) => MathF.Sqrt(f);
    public static float Sin(float f) => MathF.Sin(f);
    public static float Cos(float f) => MathF.Cos(f);
    public static float Abs(float f) => MathF.Abs(f);
    public static float Max(float a, float b) => a > b ? a : b;
    public static int Max(int a, int b) => a > b ? a : b;
    public static float Min(float a, float b) => a < b ? a : b;
    public static int Min(int a, int b) => a < b ? a : b;
    public static float Clamp(float value, float min, float max) => value < min ? min : value > max ? max : value;
    public static int Clamp(int value, int min, int max) => value < min ? min : value > max ? max : value;
    public static float Clamp01(float value) => Clamp(value, 0, 1);
    public static float Lerp(float a, float b, float t) => a + (b - a) * Clamp01(t);
    public static int RoundToInt(float f) => (int)MathF.Round(f);
    public static int FloorToInt(float f) => (int)MathF.Floor(f);
    public static int CeilToInt(float f) => (int)MathF.Ceiling(f);
}

public struct LayerMask
{
    public int value { get; set; }
    public static implicit operator int(LayerMask mask) => mask.value;
    public static implicit operator LayerMask(int intVal) => new() { value = intVal };
}

public static class Random
{
    /// <summary>The maximum can come up, unlike in the version for whole numbers.</summary>
    public static float Range(float minInclusive, float maxInclusive) =>
        minInclusive + (maxInclusive - minInclusive) * value;
    public static int Range(int minInclusive, int maxExclusive) =>
        maxExclusive <= minInclusive ? minInclusive : System.Random.Shared.Next(minInclusive, maxExclusive);
    public static float value => System.Random.Shared.NextSingle();

    public static Vector3 onUnitSphere
    {
        get
        {
            float y = Range(-1f, 1f), angle = Range(0f, MathF.Tau), ring = MathF.Sqrt(1 - y * y);
            return new(ring * MathF.Cos(angle), y, ring * MathF.Sin(angle));
        }
    }

    public static Quaternion rotation
    {
        get
        {
            Vector3 axis = onUnitSphere;
            var (sin, cos) = MathF.SinCos(Range(0f, MathF.PI));
            return new(axis.x * sin, axis.y * sin, axis.z * sin, cos);
        }
    }
}

public static class Time
{
    private static readonly long Start = Stopwatch.GetTimestamp();

    /// <summary>Seconds since the bridge started.</summary>
    public static float time => (float)Stopwatch.GetElapsedTime(Start).TotalSeconds;
    public static float realtimeSinceStartup => time;
    /// <summary>Since the frame before this one.</summary>
    public static float deltaTime { get; internal set; }
}
