using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Owner-thread admission (AC-PRE-01). The damage pipeline tests in
/// DamageAdmissionTests additionally prove the damage entry point uses a guard;
/// these tests prove the guard semantics themselves. No timing sleeps are used:
/// the foreign thread is a Task.Run thread that cannot be the blocked caller.
/// </summary>
public sealed class OwnerThreadTests
{
    [Test("AC-PRE-01 OwnerThread_GuardAdmitsOwner_AndRejectsForeignThread")]
    public void OwnerThread_GuardAdmitsOwner_AndRejectsForeignThread()
    {
        var guard = OwnerThreadGuard.Capture("owner-test");

        Assert.True(guard.IsOwnerThread, "the capturing thread is the owner thread");
        Assert.True(guard.Verify(), "Verify() agrees with IsOwnerThread");
        Assert.True(guard.TryAdmit().IsAdmitted, "TryAdmit admits the owner thread");

        var observed = new ForeignThreadObservation();
        Task.Run(() =>
        {
            observed.WasOwnerThread = guard.IsOwnerThread;
            observed.Admission = guard.TryAdmit();
            observed.ExpectedThreadId = guard.OwnerThreadId;
            observed.ActualThreadId = Environment.CurrentManagedThreadId;
        }).GetAwaiter().GetResult();

        Assert.False(observed.WasOwnerThread, "a thread-pool thread is not the owner thread");
        Assert.True(observed.Admission.IsRejected, "TryAdmit rejects a foreign thread");
        Assert.Equal(OwnerThreadAdmissionStatus.WrongThread, observed.Admission.Status,
            "rejection status is the typed WrongThread value");
        Assert.Equal(observed.ExpectedThreadId, observed.Admission.ExpectedThreadId,
            "admission reports the expected owner thread id");
        Assert.Equal(observed.ActualThreadId, observed.Admission.ActualThreadId,
            "admission reports the actual foreign thread id");
        Assert.NotEqual(observed.ExpectedThreadId, observed.ActualThreadId,
            "the foreign thread id differs from the owner thread id");
    }

    [Test("AC-PRE-01 OwnerThread_AssertThrowsTypedViolationOffOwnerThread")]
    public void OwnerThread_AssertThrowsTypedViolationOffOwnerThread()
    {
        var guard = OwnerThreadGuard.Capture("assert-test");
        var ownerId = guard.OwnerThreadId;
        var expectedWasCurrentOnForeignThread = true;

        var exception = Assert.Throws<OwnerThreadViolationException>(
            () => Task.Run(() =>
            {
                try
                {
                    guard.Assert("damage.apply");
                }
                catch (OwnerThreadViolationException caught)
                {
                    // IsCurrentThread is evaluated against the thread reading it, so
                    // the foreign caller must observe this before the owner catches.
                    expectedWasCurrentOnForeignThread = caught.Expected.IsCurrentThread;
                    throw;
                }
            }).GetAwaiter().GetResult(),
            "Assert on a foreign thread throws a typed violation");

        Assert.Equal("damage.apply", exception.Operation, "violation names the guarded operation");
        Assert.Equal(ownerId, exception.Expected.ThreadId, "violation records the expected owner thread");
        Assert.NotEqual(ownerId, exception.ActualThreadId, "violation records the foreign caller thread");
        Assert.False(expectedWasCurrentOnForeignThread,
            "the exception's expectation is not the foreign caller's current thread");
    }

    [Test("AC-PRE-01 OwnerThread_TryRunDoesNotExecuteOffOwnerThread")]
    public void OwnerThread_TryRunDoesNotExecuteOffOwnerThread()
    {
        var guard = OwnerThreadGuard.Capture("tryrun-test");
        var executedOnForeignThread = false;

        var admission = default(OwnerThreadAdmission);
        Task.Run(() =>
        {
            admission = guard.TryRun(() => { executedOnForeignThread = true; });
        }).GetAwaiter().GetResult();

        Assert.True(admission.IsRejected, "TryRun reports rejection to the foreign caller");
        Assert.False(executedOnForeignThread, "TryRun does not execute the action off the owner thread");

        var executedOnOwnerThread = false;
        var ownerAdmission = guard.TryRun(() => { executedOnOwnerThread = true; });
        Assert.True(ownerAdmission.IsAdmitted, "TryRun admits the owner thread");
        Assert.True(executedOnOwnerThread, "TryRun executes the action on the owner thread");
    }

    [Test("AC-PRE-01 OwnerThread_UncapturedAffinityNeverMatches")]
    public void OwnerThread_UncapturedAffinityNeverMatches()
    {
        var uncaptured = default(OwnerThreadAffinity);

        Assert.False(uncaptured.IsCaptured, "a default affinity is uncaptured");
        Assert.False(uncaptured.IsCurrentThread, "an uncaptured affinity does not match the current thread");
        Assert.False(uncaptured.Matches(OwnerThreadAffinity.Capture("other")),
            "an uncaptured affinity does not match a captured one");

        var captured = OwnerThreadAffinity.Capture("captured");
        Assert.True(captured.IsCaptured, "Capture produces a captured affinity");
        Assert.True(captured.IsCurrentThread, "Capture matches the capturing thread");
        Assert.True(captured.Matches(OwnerThreadAffinity.ForThread(captured.ThreadId, "same-id")),
            "a same-id affinity matches for tests");

        Assert.Throws<ArgumentOutOfRangeException>(
            () => OwnerThreadAffinity.ForThread(0),
            "thread id zero is rejected as an affinity");
    }

    private sealed class ForeignThreadObservation
    {
        public bool WasOwnerThread { get; set; }
        public OwnerThreadAdmission Admission { get; set; }
        public int ExpectedThreadId { get; set; }
        public int ActualThreadId { get; set; }
    }
}
