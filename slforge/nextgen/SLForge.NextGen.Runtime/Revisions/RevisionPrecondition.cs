using System;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Runtime.Revisions;

/// <summary>
/// The revision precondition attached to a mutation or command.
/// </summary>
/// <remarks>
/// <para>
/// <see cref="None"/> means "no revision requirement" (unconditional mutation; used only where the
/// command contract explicitly allows it). <see cref="Exact(Revision)"/> is compare-and-swap: the commit
/// succeeds only when the entity's current revision equals the expected revision. When it does not, the
/// commit must fail with <see cref="OperationStatus.RevisionMismatch"/> and must leave state untouched.
/// </para>
/// <para>
/// The precondition is a value type and is safe to copy across threads, but the check-and-commit pair
/// must run on the owner thread as one atomic step (no <c>await</c>, no yielding between check and commit).
/// </para>
/// </remarks>
public readonly struct RevisionPrecondition : IEquatable<RevisionPrecondition>
{
    private readonly bool _hasExpectation;
    private readonly Revision _expected;

    private RevisionPrecondition(Revision expected)
    {
        _hasExpectation = true;
        _expected = expected;
    }

    /// <summary>No revision requirement; the commit is unconditional.</summary>
    public static RevisionPrecondition None => default;

    /// <summary>
    /// Requires the current revision to equal <paramref name="expected"/>.
    /// </summary>
    public static RevisionPrecondition Exact(Revision expected) => new(expected);

    /// <summary><see langword="true"/> when a specific revision is required.</summary>
    public bool HasExpectation => _hasExpectation;

    /// <summary><see langword="true"/> when no revision is required.</summary>
    public bool IsNone => !_hasExpectation;

    /// <summary>
    /// The expected revision. Only valid when <see cref="HasExpectation"/> is <see langword="true"/>.
    /// </summary>
    /// <exception cref="InvalidOperationException">No expectation is set (<see cref="None"/>).</exception>
    public Revision Expected => _hasExpectation
        ? _expected
        : throw new InvalidOperationException("The precondition is None and has no expected revision.");

    /// <summary>
    /// Returns <see langword="true"/> when <paramref name="current"/> satisfies this precondition.
    /// </summary>
    public bool Matches(Revision current) => !_hasExpectation || _expected == current;

    /// <summary>
    /// Checks <paramref name="current"/> against this precondition without mutating anything.
    /// </summary>
    /// <param name="current">The entity's current revision.</param>
    /// <param name="error">
    /// On failure, a typed <see cref="ErrorCode.RevisionMismatch"/> error carrying <c>expectedRevision</c>
    /// and <c>actualRevision</c> details; on success, <see langword="null"/>.
    /// </param>
    /// <returns><see langword="true"/> when the precondition is satisfied.</returns>
    public bool TryCheck(Revision current, out OperationError? error)
    {
        if (!_hasExpectation || _expected == current)
        {
            error = null;
            return true;
        }

        error = OperationError.RevisionMismatch(_expected, current);
        return false;
    }

    /// <summary>
    /// Checks <paramref name="current"/> and returns a non-throwing result carrying a typed
    /// <see cref="OperationStatus.RevisionMismatch"/> failure on mismatch.
    /// </summary>
    public OperationResult Check(Revision current)
    {
        return TryCheck(current, out OperationError? error)
            ? OperationResult.Applied
            : OperationResult.Failure(OperationStatus.RevisionMismatch, error!);
    }

    /// <inheritdoc />
    public bool Equals(RevisionPrecondition other)
    {
        return _hasExpectation == other._hasExpectation && (!_hasExpectation || _expected == other._expected);
    }

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is RevisionPrecondition other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode() => _hasExpectation ? _expected.GetHashCode() : 0;

    /// <inheritdoc />
    public override string ToString() => _hasExpectation ? $"Exact({_expected})" : "None";

    /// <summary>Returns <see langword="true"/> when both preconditions are equivalent.</summary>
    public static bool operator ==(RevisionPrecondition left, RevisionPrecondition right) => left.Equals(right);

    /// <summary>Returns <see langword="true"/> when the preconditions differ.</summary>
    public static bool operator !=(RevisionPrecondition left, RevisionPrecondition right) => !left.Equals(right);
}
