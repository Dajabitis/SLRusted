namespace UnityEngine.UIElements;

public enum LengthUnit { Pixel, Percent }

public struct Length(float value, LengthUnit unit) : IEquatable<Length>
{
    public Length(float value) : this(value, LengthUnit.Pixel) { }

    public float value { get; set; } = value;
    public LengthUnit unit { get; set; } = unit;

    public static Length Pixels(float value) => new(value, LengthUnit.Pixel);
    public static Length Percent(float value) => new(value, LengthUnit.Percent);
    public static implicit operator Length(float value) => new(value);
    public static bool operator ==(Length a, Length b) => a.Equals(b);
    public static bool operator !=(Length a, Length b) => !a.Equals(b);
    public readonly bool Equals(Length other) => value == other.value && unit == other.unit;
    public override readonly bool Equals(object? other) => other is Length length && Equals(length);
    public override readonly int GetHashCode() => HashCode.Combine(value, unit);
}

public class VisualElement;

public class Label : VisualElement;
