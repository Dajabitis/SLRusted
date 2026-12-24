using System;
using System.Threading;

namespace SLForge.NextGen.Runtime.Threading;

/// <summary>
/// Owner-thread affinity guard. The guard records the thread that constructed it
/// and answers, without blocking, whether the caller is that thread. It never
/// marshals work, waits, or takes a lock; callers decide how to route rejected
/// work. All members are safe to call from any thread.
/// </summary>
/// <remarks>
/// Trusted in-process limits: the guard relies on <see cref="Thread.ManagedThreadId"/>,
/// which is only unique while the owning thread is alive. The runtime
/// (async/await, thread-pool reuse, or a custom scheduler) can resume logical work
/// on a different managed thread; such a continuation is rejected as
/// <see cref="OwnerThreadAdmissionStatus.WrongThread"/> until it is re-marshalled.
/// There is no asynchronous flow capture and no context restoration. A malicious
/// in-process plugin can still call unguarded code; the guard is an admission and
/// diagnostic boundary, not a security boundary.
/// </remarks>
public sealed class OwnerThreadGuard
{
    private readonly OwnerThreadAffinity _affinity;

    /// <summary>Creates a guard bound to the current thread.</summary>
    public OwnerThreadGuard(string label = "owner")
        : this(OwnerThreadAffinity.Capture(label))
    {
    }

    /// <summary>Creates a guard bound to an explicit affinity.</summary>
    public OwnerThreadGuard(OwnerThreadAffinity affinity)
    {
        if (!affinity.IsCaptured)
        {
            throw new ArgumentException("An owner-thread guard requires a captured affinity.", nameof(affinity));
        }

        _affinity = affinity;
    }

    /// <summary>Captures the current thread as the owner and returns a guard for it.</summary>
    public static OwnerThreadGuard Capture(string label = "owner") => new(label);

    /// <summary>The recorded owner thread affinity.</summary>
    public OwnerThreadAffinity Affinity => _affinity;

    /// <summary>Managed id of the owner thread.</summary>
    public int OwnerThreadId => _affinity.ThreadId;

    /// <summary>Diagnostic label supplied at capture time.</summary>
    public string Label => _affinity.Label ?? "owner";

    /// <summary>True when called from the owner thread.</summary>
    public bool IsOwnerThread => _affinity.IsCurrentThread;

    /// <summary>Non-throwing check: true when the caller is the owner thread.</summary>
    public bool Verify() => IsOwnerThread;

    /// <summary>Typed admission check. Never throws and never blocks.</summary>
    public OwnerThreadAdmission TryAdmit()
    {
        var actual = Thread.CurrentThread.ManagedThreadId;
        return IsOwnerThread
            ? OwnerThreadAdmission.Admit(_affinity.ThreadId, actual)
            : OwnerThreadAdmission.Reject(_affinity.ThreadId, actual);
    }

    /// <summary>Throws <see cref="OwnerThreadViolationException"/> when not on the owner thread.</summary>
    public void Assert(string operation = "operation")
    {
        if (!IsOwnerThread)
        {
            throw new OwnerThreadViolationException(operation, _affinity, Thread.CurrentThread.ManagedThreadId);
        }
    }

    /// <summary>Runs an action only on the owner thread; throws otherwise.</summary>
    public void Run(Action action, string operation = "operation")
    {
        ArgumentNullException.ThrowIfNull(action);
        Assert(operation);
        action();
    }

    /// <summary>Runs a function only on the owner thread; throws otherwise.</summary>
    public T Run<T>(Func<T> func, string operation = "operation")
    {
        ArgumentNullException.ThrowIfNull(func);
        Assert(operation);
        return func();
    }

    /// <summary>
    /// Runs an action if the caller is on the owner thread and returns the typed
    /// admission. Exceptions thrown by the action propagate unchanged.
    /// </summary>
    public OwnerThreadAdmission TryRun(Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        var admission = TryAdmit();
        if (admission.IsAdmitted)
        {
            action();
        }

        return admission;
    }

    /// <summary>
    /// Runs a function if the caller is on the owner thread. <paramref name="result"/>
    /// is default when admission is rejected, so callers must check the returned
    /// admission before using the result.
    /// </summary>
    public OwnerThreadAdmission TryRun<T>(Func<T> func, out T? result)
    {
        ArgumentNullException.ThrowIfNull(func);
        var admission = TryAdmit();
        result = admission.IsAdmitted ? func() : default;
        return admission;
    }

    public override string ToString() => $"owner-thread guard ({_affinity})";
}
