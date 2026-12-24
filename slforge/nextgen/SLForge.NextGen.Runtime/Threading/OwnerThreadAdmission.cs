namespace SLForge.NextGen.Runtime.Threading;

/// <summary>Why an owner-thread admission was accepted or rejected.</summary>
public enum OwnerThreadAdmissionStatus
{
    /// <summary>The caller was on the owner thread; the operation may run.</summary>
    Admitted = 0,

    /// <summary>The caller was not on the owner thread; the operation must not run.</summary>
    WrongThread = 1
}

/// <summary>
/// Typed result of an owner-thread admission check. Prefer this over exceptions
/// when the caller can route the rejected work (for example to a queue); use
/// <see cref="OwnerThreadGuard.Assert"/> only for programmer errors.
/// </summary>
public readonly record struct OwnerThreadAdmission
{
    private OwnerThreadAdmission(OwnerThreadAdmissionStatus status, int expectedThreadId, int actualThreadId)
    {
        Status = status;
        ExpectedThreadId = expectedThreadId;
        ActualThreadId = actualThreadId;
    }

    public OwnerThreadAdmissionStatus Status { get; }

    public int ExpectedThreadId { get; }

    public int ActualThreadId { get; }

    public bool IsAdmitted => Status == OwnerThreadAdmissionStatus.Admitted;

    public bool IsRejected => Status != OwnerThreadAdmissionStatus.Admitted;

    public static OwnerThreadAdmission Admit(int expectedThreadId, int actualThreadId) =>
        new(OwnerThreadAdmissionStatus.Admitted, expectedThreadId, actualThreadId);

    public static OwnerThreadAdmission Reject(int expectedThreadId, int actualThreadId) =>
        new(OwnerThreadAdmissionStatus.WrongThread, expectedThreadId, actualThreadId);

    public override string ToString() =>
        IsAdmitted
            ? $"admitted (thread {ActualThreadId})"
            : $"rejected: expected owner thread {ExpectedThreadId}, caller was thread {ActualThreadId}";
}
