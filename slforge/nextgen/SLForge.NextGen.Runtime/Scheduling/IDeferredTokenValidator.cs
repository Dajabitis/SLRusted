using System;

namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Optional liveness check for a <see cref="DeferredToken"/> performed at the
/// moment deferred work becomes due. It is asked only when the token is not
/// empty. Return false to suppress the callback (for example, an entity that no
/// longer exists). The check runs on the thread calling
/// <see cref="DeferredScheduler.RunDue"/> while the scheduler's bookkeeping lock
/// is held, so it must not block, call into unrelated locks, or run callbacks.
/// If it throws, the exception is caught and isolated, the work is rejected as
/// <see cref="DeferredCloseReason.InvalidToken"/>, its handle is closed and its
/// lease released, and the exception is reported in
/// <see cref="DeferredRunResult.Faults"/>.
/// </summary>
public interface IDeferredTokenValidator
{
    /// <summary>True when the token still owns the scheduled work.</summary>
    bool IsValid(DeferredToken token);
}

/// <summary>Adapter that lets a delegate act as an <see cref="IDeferredTokenValidator"/>.</summary>
public sealed class DelegatedTokenValidator : IDeferredTokenValidator
{
    private readonly Func<DeferredToken, bool> _predicate;

    public DelegatedTokenValidator(Func<DeferredToken, bool> predicate)
    {
        ArgumentNullException.ThrowIfNull(predicate);
        _predicate = predicate;
    }

    public bool IsValid(DeferredToken token) => _predicate(token);
}
