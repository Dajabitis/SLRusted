using System.Diagnostics;

namespace UnityEngine;

public struct Vector2(float x, float y) : IEquatable<Vector2>
{
    public float x = x, y = y;

    public static Vector2 zero => default;
    public static Vector2 one => new(1, 1);
    public static Vector2 up => new(0, 1);
    public static Vector2 down => new(0, -1);
    public static Vector2 left => new(-1, 0);
    public static Vector2 right => new(1, 0);

    public readonly float sqrMagnitude => x * x + y * y;
    public readonly float magnitude => MathF.Sqrt(sqrMagnitude);
    public readonly Vector2 normalized => ((Vector3)this).normalized;

    public static float Distance(Vector2 a, Vector2 b) => (a - b).magnitude;
    public static float Dot(Vector2 lhs, Vector2 rhs) => lhs.x * rhs.x + lhs.y * rhs.y;
    public static Vector2 Lerp(Vector2 a, Vector2 b, float t) => a + (b - a) * Mathf.Clamp01(t);

    public static Vector2 operator +(Vector2 a, Vector2 b) => new(a.x + b.x, a.y + b.y);
    public static Vector2 operator -(Vector2 a, Vector2 b) => new(a.x - b.x, a.y - b.y);
    public static Vector2 operator -(Vector2 a) => new(-a.x, -a.y);
    public static Vector2 operator *(Vector2 a, float d) => new(a.x * d, a.y * d);
    public static Vector2 operator *(float d, Vector2 a) => a * d;
    public static Vector2 operator /(Vector2 a, float d) => new(a.x / d, a.y / d);
    public static bool operator ==(Vector2 lhs, Vector2 rhs) => (lhs - rhs).sqrMagnitude < 9.99999944e-11f;
    public static bool operator !=(Vector2 lhs, Vector2 rhs) => !(lhs == rhs);
    public static implicit operator Vector2(Vector3 v) => new(v.x, v.y);
    public static implicit operator Vector3(Vector2 v) => new(v.x, v.y, 0);

    public readonly bool Equals(Vector2 other) => x == other.x && y == other.y;
    public override readonly bool Equals(object? other) => other is Vector2 value && Equals(value);
    public override readonly int GetHashCode() => HashCode.Combine(x, y);
    public override readonly string ToString() => FormattableString.Invariant($"({x:F2}, {y:F2})");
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
    public static Vector3 back => new(0, 0, -1);
    public static Vector3 right => new(1, 0, 0);
    public static Vector3 left => new(-1, 0, 0);

    public float this[int index]
    {
        readonly get => index switch { 0 => x, 1 => y, 2 => z, _ => throw new IndexOutOfRangeException("Invalid Vector3 index!") };
        set => _ = index switch { 0 => x = value, 1 => y = value, 2 => z = value, _ => throw new IndexOutOfRangeException("Invalid Vector3 index!") };
    }

    public readonly float sqrMagnitude => x * x + y * y + z * z;
    public readonly float magnitude => MathF.Sqrt(sqrMagnitude);
    // Unity gives zero for what is too short to have a direction.
    public readonly Vector3 normalized => magnitude is > 1e-5f and var length ? this / length : zero;
    public void Normalize() => this = normalized;
    public void Set(float newX, float newY, float newZ) => (x, y, z) = (newX, newY, newZ);

    public static float Distance(Vector3 a, Vector3 b) => (a - b).magnitude;
    public static float SqrMagnitude(Vector3 vector) => vector.sqrMagnitude;
    public static float Magnitude(Vector3 vector) => vector.magnitude;
    public static Vector3 Normalize(Vector3 value) => value.normalized;
    public static float Dot(Vector3 a, Vector3 b) => a.x * b.x + a.y * b.y + a.z * b.z;
    public static Vector3 Cross(Vector3 lhs, Vector3 rhs) =>
        new(lhs.y * rhs.z - lhs.z * rhs.y, lhs.z * rhs.x - lhs.x * rhs.z, lhs.x * rhs.y - lhs.y * rhs.x);
    public static Vector3 Scale(Vector3 a, Vector3 b) => new(a.x * b.x, a.y * b.y, a.z * b.z);
    public static Vector3 Min(Vector3 lhs, Vector3 rhs) => new(MathF.Min(lhs.x, rhs.x), MathF.Min(lhs.y, rhs.y), MathF.Min(lhs.z, rhs.z));
    public static Vector3 Max(Vector3 lhs, Vector3 rhs) => new(MathF.Max(lhs.x, rhs.x), MathF.Max(lhs.y, rhs.y), MathF.Max(lhs.z, rhs.z));
    public static Vector3 Lerp(Vector3 a, Vector3 b, float t) => LerpUnclamped(a, b, Mathf.Clamp01(t));
    public static Vector3 LerpUnclamped(Vector3 a, Vector3 b, float t) => a + (b - a) * t;
    public static Vector3 ClampMagnitude(Vector3 vector, float maxLength) =>
        vector.sqrMagnitude > maxLength * maxLength ? vector.normalized * maxLength : vector;
    public static Vector3 Project(Vector3 vector, Vector3 onNormal) =>
        onNormal.sqrMagnitude < Mathf.Epsilon ? zero : onNormal * (Dot(vector, onNormal) / onNormal.sqrMagnitude);
    public static Vector3 ProjectOnPlane(Vector3 vector, Vector3 planeNormal) => vector - Project(vector, planeNormal);
    public static Vector3 MoveTowards(Vector3 current, Vector3 target, float maxDistanceDelta)
    {
        Vector3 way = target - current;
        return way.sqrMagnitude == 0 || (maxDistanceDelta >= 0 && way.sqrMagnitude <= maxDistanceDelta * maxDistanceDelta)
            ? target
            : current + way / way.magnitude * maxDistanceDelta;
    }
    /// <summary>In degrees.</summary>
    public static float Angle(Vector3 from, Vector3 to)
    {
        float lengths = MathF.Sqrt(from.sqrMagnitude * to.sqrMagnitude);
        return lengths < 1e-15f ? 0 : MathF.Acos(Mathf.Clamp(Dot(from, to) / lengths, -1, 1)) * Mathf.Rad2Deg;
    }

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
    public override readonly string ToString() => ToString("F2");
    public readonly string ToString(string format)
    {
        var plain = System.Globalization.CultureInfo.InvariantCulture;
        return $"({x.ToString(format, plain)}, {y.ToString(format, plain)}, {z.ToString(format, plain)})";
    }
}

public struct Vector4(float x, float y, float z, float w)
{
    public float x = x, y = y, z = z, w = w;
}

public struct Quaternion(float x, float y, float z, float w) : IEquatable<Quaternion>
{
    public float x = x, y = y, z = z, w = w;

    public static Quaternion identity => new(0, 0, 0, 1);

    /// <summary>In degrees, around z, then x, then y.</summary>
    public static Quaternion Euler(float x, float y, float z) =>
        AngleAxis(y, Vector3.up) * AngleAxis(x, Vector3.right) * AngleAxis(z, Vector3.forward);
    public static Quaternion Euler(Vector3 euler) => Euler(euler.x, euler.y, euler.z);

    public static Quaternion AngleAxis(float angle, Vector3 axis)
    {
        var (sin, cos) = MathF.SinCos(angle * Mathf.Deg2Rad / 2);
        axis = axis.normalized;
        return axis == Vector3.zero ? identity : new(axis.x * sin, axis.y * sin, axis.z * sin, cos);
    }

    public Vector3 eulerAngles
    {
        readonly get
        {
            Quaternion q = normalized;
            float sinX = 2 * (q.x * q.w - q.y * q.z);
            // Looking straight up or down, y and z turn the same way, and all of it counts as y.
            bool isUpright = MathF.Abs(sinX) > 0.999999f;
            float turnX = isUpright ? MathF.CopySign(MathF.PI / 2, sinX) : MathF.Asin(sinX);
            float turnY = isUpright
                ? MathF.Atan2(2 * (q.y * q.w - q.x * q.z), 1 - 2 * (q.y * q.y + q.z * q.z))
                : MathF.Atan2(2 * (q.x * q.z + q.y * q.w), 1 - 2 * (q.x * q.x + q.y * q.y));
            float turnZ = isUpright ? 0 : MathF.Atan2(2 * (q.x * q.y + q.z * q.w), 1 - 2 * (q.x * q.x + q.z * q.z));
            return new(Degrees(turnX), Degrees(turnY), Degrees(turnZ));
        }
        set => this = Euler(value);
    }
    private static float Degrees(float radians) => Mathf.Repeat(radians * Mathf.Rad2Deg, 360);

    public readonly Quaternion normalized => MathF.Sqrt(Dot(this, this)) is > 1e-6f and var length
        ? new(x / length, y / length, z / length, w / length)
        : identity;

    public static float Dot(Quaternion a, Quaternion b) => a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
    public static Quaternion Normalize(Quaternion q) => q.normalized;
    public static Quaternion Inverse(Quaternion rotation) => new(-rotation.x, -rotation.y, -rotation.z, rotation.w);
    /// <summary>In degrees.</summary>
    public static float Angle(Quaternion a, Quaternion b) =>
        Mathf.Min(MathF.Abs(Dot(a, b)), 1) is var near && near > 1 - 1e-6f ? 0 : MathF.Acos(near) * 2 * Mathf.Rad2Deg;

    public static Quaternion LookRotation(Vector3 forward) => LookRotation(forward, Vector3.up);
    public static Quaternion LookRotation(Vector3 forward, Vector3 upwards)
    {
        Vector3 z = forward.normalized;
        if (z == Vector3.zero)
            return identity;
        Vector3 x = Vector3.Cross(upwards, z).normalized;
        if (x == Vector3.zero)
            return FromToRotation(Vector3.forward, z);
        Vector3 y = Vector3.Cross(z, x);
        // The largest part is the one to divide by.
        float trace = x.x + y.y + z.z;
        if (trace > 0)
            return new Quaternion(y.z - z.y, z.x - x.z, x.y - y.x, 1 + trace).normalized;
        if (x.x >= y.y && x.x >= z.z)
            return new Quaternion(1 + x.x - y.y - z.z, x.y + y.x, x.z + z.x, y.z - z.y).normalized;
        return y.y >= z.z
            ? new Quaternion(x.y + y.x, 1 + y.y - x.x - z.z, y.z + z.y, z.x - x.z).normalized
            : new Quaternion(x.z + z.x, y.z + z.y, 1 + z.z - x.x - y.y, x.y - y.x).normalized;
    }

    public static Quaternion FromToRotation(Vector3 fromDirection, Vector3 toDirection)
    {
        Vector3 axis = Vector3.Cross(fromDirection, toDirection);
        float angle = Vector3.Angle(fromDirection, toDirection);
        // Opposite directions have no axis of their own.
        if (axis == Vector3.zero && angle > 90)
            axis = Vector3.Cross(fromDirection, MathF.Abs(fromDirection.normalized.y) < 0.9f ? Vector3.up : Vector3.right);
        return AngleAxis(angle, axis);
    }

    public static Quaternion Lerp(Quaternion a, Quaternion b, float t)
    {
        t = Mathf.Clamp01(t);
        float to = Dot(a, b) < 0 ? -t : t, from = 1 - t;
        return new Quaternion(a.x * from + b.x * to, a.y * from + b.y * to, a.z * from + b.z * to, a.w * from + b.w * to).normalized;
    }

    public static Quaternion Slerp(Quaternion a, Quaternion b, float t)
    {
        t = Mathf.Clamp01(t);
        float near = Dot(a, b), sign = near < 0 ? -1 : 1, angle = MathF.Acos(Mathf.Min(near * sign, 1));
        if (angle < 1e-3f)
            return Lerp(a, b, t);
        float from = MathF.Sin((1 - t) * angle) / MathF.Sin(angle), to = sign * MathF.Sin(t * angle) / MathF.Sin(angle);
        return new(a.x * from + b.x * to, a.y * from + b.y * to, a.z * from + b.z * to, a.w * from + b.w * to);
    }

    public static Quaternion RotateTowards(Quaternion from, Quaternion to, float maxDegreesDelta) =>
        Angle(from, to) is var angle && angle == 0 ? to : Slerp(from, to, maxDegreesDelta / angle);

    public static Quaternion operator *(Quaternion a, Quaternion b) => new(
        a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        a.w * b.y + a.y * b.w + a.z * b.x - a.x * b.z,
        a.w * b.z + a.z * b.w + a.x * b.y - a.y * b.x,
        a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z);

    public static Vector3 operator *(Quaternion rotation, Vector3 point)
    {
        Vector3 axis = new(rotation.x, rotation.y, rotation.z), turn = 2 * Vector3.Cross(axis, point);
        return point + rotation.w * turn + Vector3.Cross(axis, turn);
    }

    public static bool operator ==(Quaternion lhs, Quaternion rhs) => Dot(lhs, rhs) > 0.999999f;
    public static bool operator !=(Quaternion lhs, Quaternion rhs) => !(lhs == rhs);
    public readonly bool Equals(Quaternion other) => x == other.x && y == other.y && z == other.z && w == other.w;
    public override readonly bool Equals(object? other) => other is Quaternion value && Equals(value);
    public override readonly int GetHashCode() => HashCode.Combine(x, y, z, w);
    public override readonly string ToString() => FormattableString.Invariant($"({x:F5}, {y:F5}, {z:F5}, {w:F5})");
}

public partial struct Color(float r, float g, float b, float a) : IEquatable<Color>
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

    public static Color Lerp(Color a, Color b, float t)
    {
        t = Mathf.Clamp01(t);
        return new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t);
    }

    /// <summary>All from 0 to 1.</summary>
    public static Color HSVToRGB(float H, float S, float V)
    {
        float turn = H * 6;
        float Part(int shift)
        {
            float at = (shift + turn) % 6;
            return V - V * S * Mathf.Clamp01(Mathf.Min(at, 4 - at));
        }
        return new(Part(5), Part(3), Part(1));
    }

    public static void RGBToHSV(Color rgbColor, out float H, out float S, out float V)
    {
        var (r, g, b) = (rgbColor.r, rgbColor.g, rgbColor.b);
        V = Mathf.Max(r, Mathf.Max(g, b));
        float range = V - Mathf.Min(r, Mathf.Min(g, b));
        (H, S) = (0, V == 0 ? 0 : range / V);
        if (range == 0)
            return;
        H = (V == r ? (g - b) / range : V == g ? 2 + (b - r) / range : 4 + (r - g) / range) / 6;
        if (H < 0)
            H++;
    }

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

public static class ColorUtility
{
    private static readonly Dictionary<string, uint> Names = new(StringComparer.OrdinalIgnoreCase)
    {
        ["red"] = 0xff0000, ["cyan"] = 0x00ffff, ["blue"] = 0x0000ff, ["darkblue"] = 0x0000a0, ["lightblue"] = 0xadd8e6,
        ["purple"] = 0x800080, ["yellow"] = 0xffff00, ["lime"] = 0x00ff00, ["fuchsia"] = 0xff00ff, ["white"] = 0xffffff,
        ["silver"] = 0xc0c0c0, ["grey"] = 0x808080, ["black"] = 0x000000, ["orange"] = 0xffa500, ["brown"] = 0xa52a2a,
        ["maroon"] = 0x800000, ["green"] = 0x008000, ["olive"] = 0x808000, ["navy"] = 0x000080, ["teal"] = 0x008080,
        ["aqua"] = 0x00ffff, ["magenta"] = 0xff00ff,
    };

    /// <summary><c>#RGB</c>, <c>#RGBA</c>, <c>#RRGGBB</c>, <c>#RRGGBBAA</c> or one of the names.</summary>
    public static bool TryParseHtmlString(string? htmlString, out Color color)
    {
        color = Color.white;
        if (string.IsNullOrEmpty(htmlString))
            return false;
        if (!htmlString.StartsWith('#'))
        {
            if (!Names.TryGetValue(htmlString, out uint known))
                return false;
            color = Of(known << 8 | 0xff);
            return true;
        }
        string digits = htmlString[1..];
        if (digits.Length is 3 or 4)
            digits = string.Concat(digits.Select(digit => new string(digit, 2)));
        if (digits.Length == 6)
            digits += "ff";
        if (digits.Length != 8 || !uint.TryParse(digits, System.Globalization.NumberStyles.AllowHexSpecifier, null, out uint value))
            return false;
        color = Of(value);
        return true;
    }

    public static string ToHtmlStringRGB(Color color) => ToHtmlStringRGBA(color)[..6];
    public static string ToHtmlStringRGBA(Color color) => $"{Byte(color.r):X2}{Byte(color.g):X2}{Byte(color.b):X2}{Byte(color.a):X2}";

    private static byte Byte(float part) => (byte)Mathf.RoundToInt(Mathf.Clamp01(part) * 255);
    private static Color Of(uint value) =>
        new((value >> 24) / 255f, (value >> 16 & 0xff) / 255f, (value >> 8 & 0xff) / 255f, (value & 0xff) / 255f);
}

public static class Mathf
{
    public const float PI = MathF.PI;
    public const float Infinity = float.PositiveInfinity;
    public const float NegativeInfinity = float.NegativeInfinity;
    public const float Deg2Rad = MathF.PI / 180;
    public const float Rad2Deg = 180 / MathF.PI;
    public static readonly float Epsilon = float.Epsilon;

    public static bool Approximately(float a, float b) => Abs(b - a) < Max(1e-6f * Max(Abs(a), Abs(b)), Epsilon * 8);
    public static float Tan(float f) => MathF.Tan(f);
    public static float Asin(float f) => MathF.Asin(f);
    public static float Acos(float f) => MathF.Acos(f);
    public static float Atan(float f) => MathF.Atan(f);
    public static float Atan2(float y, float x) => MathF.Atan2(y, x);
    public static float Pow(float f, float p) => MathF.Pow(f, p);
    public static float Exp(float power) => MathF.Exp(power);
    public static float Log(float f) => MathF.Log(f);
    public static float Round(float f) => MathF.Round(f);
    public static float Floor(float f) => MathF.Floor(f);
    public static float Ceil(float f) => MathF.Ceiling(f);
    public static float Sign(float f) => f >= 0 ? 1 : -1;
    public static int Abs(int value) => Math.Abs(value);
    public static float LerpUnclamped(float a, float b, float t) => a + (b - a) * t;
    public static float InverseLerp(float a, float b, float value) => a == b ? 0 : Clamp01((value - a) / (b - a));
    public static float MoveTowards(float current, float target, float maxDelta) =>
        Abs(target - current) <= maxDelta ? target : current + Sign(target - current) * maxDelta;
    public static float Repeat(float t, float length) => Clamp(t - Floor(t / length) * length, 0, length);
    public static float PingPong(float t, float length) => length - Abs(Repeat(t, length * 2) - length);
    public static float DeltaAngle(float current, float target) => Repeat(target - current + 180, 360) - 180;
    public static float SmoothStep(float from, float to, float t)
    {
        t = Clamp01(t);
        return Lerp(from, to, t * t * (3 - 2 * t));
    }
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

    /// <summary>Asks the server, which has the names from the game.</summary>
    internal static Func<string, int?> Find = _ => null;
    private static readonly Dictionary<string, int> Known = [];

    /// <summary>-1 when there is no such layer, or while the server cannot be asked.</summary>
    public static int NameToLayer(string layerName)
    {
        if (!Known.TryGetValue(layerName, out int layer) && Find(layerName) is { } found)
            Known[layerName] = layer = found;
        else if (!Known.ContainsKey(layerName))
            layer = -1;
        return layer;
    }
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
    /// <summary><see cref="deltaTime"/> without its jumps.</summary>
    public static float smoothDeltaTime { get; private set; }
    public static float unscaledDeltaTime => deltaTime;
    public static float unscaledTime => time;
    public static double timeAsDouble => Stopwatch.GetElapsedTime(Start).TotalSeconds;
    public static float timeScale => 1;
    public static float fixedDeltaTime => 0.02f;
    public static int frameCount { get; private set; }

    /// <summary>How much of a frame's time goes into the smooth one.</summary>
    private const float Smoothing = 0.2f;

    internal static void NextFrame(float seconds)
    {
        deltaTime = seconds;
        smoothDeltaTime = frameCount++ == 0 ? seconds : smoothDeltaTime + (seconds - smoothDeltaTime) * Smoothing;
    }
}
