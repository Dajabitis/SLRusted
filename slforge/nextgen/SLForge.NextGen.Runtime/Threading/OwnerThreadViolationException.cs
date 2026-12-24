using System;

namespace SLForge.NextGen.Runtime.Threading;

/// <summary>
/// Thrown by <see cref="OwnerThreadGuard.Assert"/> and the throwing Run overloads
/// when a design-time invariant ("this code only runs on the owner thread") is
/// violated. Runtime admission that can be rejected should use
/// <see cref="OwnerThreadGuard.TryAdmit"/> and <see cref="OwnerThreadGuard.TryRun(Action)"/>
/// instead of exceptions.
/// </summary>
public sealed class OwnerThreadViolationException : InvalidOperationException
{
    public OwnerThreadViolationException(string operation, OwnerThreadAffinity expected, int actualThreadId)
        : base($"'{operation}' must run on the owner thread {expected}, but the caller was thread {actualThreadId}.")
    {
        Operation = operation;
        Expected = expected;
        ActualThreadId = actualThreadId;
    }

    /// <summary>Name of the guarded operation.</summary>
    public string Operation { get; }

    /// <summary>The recorded owner affinity.</summary>
    public OwnerThreadAffinity Expected { get; }

    /// <summary>Managed id of the thread that attempted the operation.</summary>
    public int ActualThreadId { get; }
}
