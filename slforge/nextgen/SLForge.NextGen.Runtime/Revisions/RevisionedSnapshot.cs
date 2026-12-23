using System;
using System.Collections.Generic;

namespace SLForge.NextGen.Runtime.Revisions;

/// <summary>
/// An immutable snapshot of a revisioned state value.
/// </summary>
/// <typeparam name="TState">The state payload type.</typeparam>
/// <remarks>
/// Capture the revision and the state together on the owner thread. Comparing the snapshot revision with
/// the live revision via <see cref="RevisionPrecondition.Exact(Revision)"/> is the standard way to detect
/// that the state changed since the snapshot was taken. Snapshots never grant write access.
/// </remarks>
public readonly struct RevisionedSnapshot<TState> : IEquatable<RevisionedSnapshot<TState>>
{
    /// <summary>Creates a snapshot of <paramref name="state"/> at <paramref name="revision"/>.</summary>
    public RevisionedSnapshot(Revision revision, TState state)
    {
        Revision = revision;
        State = state;
    }

    /// <summary>The revision of the state at the time of the snapshot.</summary>
    public Revision Revision { get; }

    /// <summary>The captured state.</summary>
    public TState State { get; }

    /// <summary>Checks whether <paramref name="currentRevision"/> still matches this snapshot's revision.</summary>
    public bool IsCurrent(Revision currentRevision) => Revision == currentRevision;

    /// <inheritdoc />
    public bool Equals(RevisionedSnapshot<TState> other)
    {
        return Revision == other.Revision && EqualityComparer<TState>.Default.Equals(State, other.State);
    }

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is RevisionedSnapshot<TState> other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode() => HashCode.Combine(Revision, State);

    /// <inheritdoc />
    public override string ToString() => $"Revision {Revision}";
}
