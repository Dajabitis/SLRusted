using System;
using System.Threading;

namespace SLForge.NextGen.Runtime.Threading;

/// <summary>
/// Identifies the single managed thread that owns a generation's mutable state.
/// The affinity is captured from a live thread; a default value (ThreadId == 0)
/// means "uncaptured" and never matches any thread.
/// </summary>
public readonly record struct OwnerThreadAffinity
{
    private OwnerThreadAffinity(int threadId, string? label)
    {
        ThreadId = threadId;
        Label = label;
    }

    /// <summary>Managed thread id recorded at capture time. Zero when uncaptured.</summary>
    public int ThreadId { get; }

    /// <summary>Optional human-readable label for diagnostics (for example "owner").</summary>
    public string? Label { get; }

    /// <summary>True when the affinity was captured from a thread.</summary>
    public bool IsCaptured => ThreadId != 0;

    /// <summary>True when the current thread is the recorded owner thread.</summary>
    public bool IsCurrentThread => ThreadId != 0 && Thread.CurrentThread.ManagedThreadId == ThreadId;

    /// <summary>Captures the current thread as the owner.</summary>
    public static OwnerThreadAffinity Capture(string? label = null)
    {
        var thread = Thread.CurrentThread;
        return new OwnerThreadAffinity(thread.ManagedThreadId, label ?? thread.Name);
    }

    /// <summary>
    /// Builds an affinity for an already known thread id. This is only meaningful
    /// for tests or for a thread that captured its own id earlier; an id of zero or
    /// a negative value is rejected.
    /// </summary>
    public static OwnerThreadAffinity ForThread(int threadId, string? label = null)
    {
        if (threadId <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(threadId), threadId, "A managed thread id must be positive.");
        }

        return new OwnerThreadAffinity(threadId, label);
    }

    /// <summary>True when both values are captured and refer to the same managed thread.</summary>
    public bool Matches(OwnerThreadAffinity other) => IsCaptured && ThreadId == other.ThreadId;

    public override string ToString() =>
        IsCaptured ? (Label is null ? $"thread {ThreadId}" : $"thread {ThreadId} ({Label})") : "uncaptured";
}
