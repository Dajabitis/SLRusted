using System.Runtime.InteropServices;

namespace SLForge.SDK;

/// <summary>
/// Generational handle crossing the host ABI. Default (generation 0) is unassigned.
/// A handle proves identity only while the host still resolves it; always re-check
/// existence through the facades before acting on a stored handle.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct EntityHandle(uint id, uint generation) : IEquatable<EntityHandle>
{
    public uint Id { get; } = id;
    public uint Generation { get; } = generation;
    public bool Equals(EntityHandle other) => Id == other.Id && Generation == other.Generation;
    public override bool Equals(object? obj) => obj is EntityHandle other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Id, Generation);
    public override string ToString() => $"{Id}:{Generation}";
    /// <summary>A generation was assigned; this does not prove that the entity still exists.</summary>
    public bool IsAssigned => Generation != 0;
    public static bool operator ==(EntityHandle left, EntityHandle right) => left.Equals(right);
    public static bool operator !=(EntityHandle left, EntityHandle right) => !left.Equals(right);
}
