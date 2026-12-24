using System;
using System.Globalization;

namespace SLForge.NextGen.Runtime.Revisions;

/// <summary>
/// A monotonically increasing revision number for a single revisioned entity or state slot.
/// </summary>
/// <remarks>
/// <para>
/// A <see cref="Revision"/> is an immutable value. The initial revision of a freshly created entity is
/// <see cref="Initial"/> (value <c>0</c>); every successful, committed mutation advances the entity to
/// <c>current.Next()</c>. Revisions are per entity, not global.
/// </para>
/// <para>
/// Concurrency model: revisions are intended to be written only on the owning generation's owner thread
/// (the same thread that runs the game loop / event pipeline). The numeric value is a compare-and-swap
/// token: readers capture the revision they observed and pass it back as a <see cref="RevisionPrecondition"/>
/// when committing. A mismatch means another commit happened in between and the caller must re-read and
/// retry; the commit must not be applied. This type itself is thread-safe because it is immutable.
/// </para>
/// </remarks>
public readonly struct Revision : IEquatable<Revision>, IComparable<Revision>, IComparable
{
    /// <summary>The revision of a state slot that has never been committed (value <c>0</c>).</summary>
    public static readonly Revision Initial = new(0);

    /// <summary>Creates a revision from its numeric value.</summary>
    /// <param name="value">A non-negative revision number.</param>
    /// <exception cref="ArgumentOutOfRangeException"><paramref name="value"/> is negative.</exception>
    public Revision(long value)
    {
        if (value < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(value), value, "A revision value must be non-negative.");
        }

        Value = value;
    }

    /// <summary>The numeric revision value. Never negative.</summary>
    public long Value { get; }

    /// <summary><see langword="true"/> when this is the revision of a state slot before any commit.</summary>
    public bool IsInitial => Value == 0;

    /// <summary>
    /// Returns the next revision (<see cref="Value"/> + 1). This does not mutate any state; it only
    /// computes the revision that a successful commit would install.
    /// </summary>
    /// <exception cref="InvalidOperationException">The revision is at <see cref="long.MaxValue"/>.</exception>
    public Revision Next()
    {
        if (Value == long.MaxValue)
        {
            throw new InvalidOperationException("Revision cannot advance past long.MaxValue.");
        }

        return new Revision(Value + 1);
    }

    /// <inheritdoc />
    public int CompareTo(Revision other) => Value.CompareTo(other.Value);

    /// <inheritdoc />
    public int CompareTo(object? obj)
    {
        if (obj is null)
        {
            return 1;
        }

        if (obj is Revision other)
        {
            return CompareTo(other);
        }

        throw new ArgumentException($"Object must be of type {nameof(Revision)}.", nameof(obj));
    }

    /// <inheritdoc />
    public bool Equals(Revision other) => Value == other.Value;

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is Revision other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode() => Value.GetHashCode();

    /// <inheritdoc />
    public override string ToString() => Value.ToString(CultureInfo.InvariantCulture);

    /// <summary>Returns <see langword="true"/> when both revisions have the same value.</summary>
    public static bool operator ==(Revision left, Revision right) => left.Value == right.Value;

    /// <summary>Returns <see langword="true"/> when the revisions have different values.</summary>
    public static bool operator !=(Revision left, Revision right) => left.Value != right.Value;

    /// <summary>Returns <see langword="true"/> when <paramref name="left"/> is older than <paramref name="right"/>.</summary>
    public static bool operator <(Revision left, Revision right) => left.Value < right.Value;

    /// <summary>Returns <see langword="true"/> when <paramref name="left"/> is older than or equal to <paramref name="right"/>.</summary>
    public static bool operator <=(Revision left, Revision right) => left.Value <= right.Value;

    /// <summary>Returns <see langword="true"/> when <paramref name="left"/> is newer than <paramref name="right"/>.</summary>
    public static bool operator >(Revision left, Revision right) => left.Value > right.Value;

    /// <summary>Returns <see langword="true"/> when <paramref name="left"/> is newer than or equal to <paramref name="right"/>.</summary>
    public static bool operator >=(Revision left, Revision right) => left.Value >= right.Value;
}
