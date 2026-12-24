namespace UnityEngine;

/// <summary>An object of the game. A destroyed one equals null, as in Unity.</summary>
public class Object
{
    internal bool Destroyed { get; set; }

    private static bool IsNull(Object? value) => value is null || value.Destroyed;

    public static bool operator ==(Object? x, Object? y) =>
        IsNull(x) || IsNull(y) ? IsNull(x) && IsNull(y) : ReferenceEquals(x, y);
    public static bool operator !=(Object? x, Object? y) => !(x == y);
    public static implicit operator bool(Object? exists) => !IsNull(exists);
    public override bool Equals(object? other) => ReferenceEquals(this, other);
    public override int GetHashCode() => base.GetHashCode();
}

public class Component : Object;

public class Behaviour : Component;

public class MonoBehaviour : Behaviour;
