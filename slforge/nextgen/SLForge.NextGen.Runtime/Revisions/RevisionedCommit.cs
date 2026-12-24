using System;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Runtime.Revisions;

/// <summary>
/// Owner-thread helpers for compare-and-swap commits against a revisioned state slot.
/// </summary>
/// <remarks>
/// <para>
/// The helpers apply the precondition, compute <see cref="Revision.Next"/>, and invoke the supplied commit
/// callback with the revision to install. They do not store state themselves: the callback is responsible
/// for mutating the state and writing the new revision. The precondition check, the callback, and the
/// revision write must all happen in one uninterrupted step on the generation owner thread (no <c>await</c>,
/// no locking across threads). The helpers do not take locks and do not make the callback atomic on their
/// own; the caller must already be on the owner thread.
/// </para>
/// <para>
/// On a revision mismatch the callback is not invoked and <see cref="OperationStatus.RevisionMismatch"/> is
/// returned with a typed error, so no state is mutated. The commit callback must not throw; exceptions from
/// it propagate to the caller, because partial state may already have been written by the callback.
/// </para>
/// </remarks>
public static class RevisionedCommit
{
    /// <summary>
    /// Atomically checks <paramref name="expected"/> against <paramref name="current"/> and, on success,
    /// invokes <paramref name="commit"/> with the next revision. Returns the new revision on success.
    /// </summary>
    /// <exception cref="ArgumentNullException"><paramref name="commit"/> is <see langword="null"/>.</exception>
    public static OperationResult<Revision> TryAdvance(
        Revision current,
        RevisionPrecondition expected,
        Action<Revision> commit)
    {
        ArgumentNullException.ThrowIfNull(commit);

        if (!expected.TryCheck(current, out OperationError? error))
        {
            return OperationResult<Revision>.Failure(OperationStatus.RevisionMismatch, error);
        }

        if (!TryNext(current, out Revision next, out OperationResult<Revision>? overflow))
        {
            return overflow!;
        }

        commit(next);
        return OperationResult<Revision>.Success(next, OperationStatus.Applied);
    }

    /// <summary>
    /// Atomically checks <paramref name="expected"/> against <paramref name="current"/> and, on success,
    /// invokes <paramref name="commit"/> with the next revision. Returns a typed result carrying the
    /// callback's value; <paramref name="committedRevision"/> receives the installed revision or, on
    /// failure, <paramref name="current"/> unchanged.
    /// </summary>
    /// <exception cref="ArgumentNullException"><paramref name="commit"/> is <see langword="null"/>.</exception>
    public static OperationResult<TResult> TryApply<TResult>(
        Revision current,
        RevisionPrecondition expected,
        Func<Revision, TResult> commit,
        out Revision committedRevision)
    {
        ArgumentNullException.ThrowIfNull(commit);
        committedRevision = current;

        if (!expected.TryCheck(current, out OperationError? error))
        {
            return OperationResult<TResult>.Failure(OperationStatus.RevisionMismatch, error);
        }

        if (!TryNext(current, out Revision next, out OperationResult<Revision>? overflow))
        {
            return OperationResult<TResult>.Failure(OperationStatus.Rejected, overflow!.Error);
        }

        TResult value = commit(next);
        committedRevision = next;
        return OperationResult<TResult>.Success(value, OperationStatus.Applied);
    }

    private static bool TryNext(Revision current, out Revision next, out OperationResult<Revision>? overflow)
    {
        try
        {
            next = current.Next();
            overflow = null;
            return true;
        }
        catch (InvalidOperationException)
        {
            next = current;
            overflow = OperationResult<Revision>.Failure(
                OperationStatus.Rejected,
                OperationError.Create(ErrorCode.RevisionOverflow, "Revision space is exhausted."));
            return false;
        }
    }
}
