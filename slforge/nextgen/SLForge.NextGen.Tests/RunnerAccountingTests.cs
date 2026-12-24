namespace SLForge.NextGen.Tests;

/// <summary>
/// The runner must never turn a partial run into a pass. These tests pin the
/// accounting gate: discovered, executed, passed, failed and skipped must agree,
/// and any skip or missing execution is a failure rather than a green run.
/// </summary>
public sealed class RunnerAccountingTests
{
    [Test("Accounting_FullExecution_IsSuccess")]
    public void FullExecutionIsSuccess()
    {
        var summary = Summary(discovered: 2, executed: 2, passed: 2, failed: 0);

        Assert.True(summary.AccountingConsistent, "every discovered test was executed and recorded");
        Assert.Equal(0, summary.Skipped, "a complete run skips nothing");
        Assert.True(summary.Success, "a complete passing run succeeds");
    }

    [Test("Accounting_DiscoveredButNotExecuted_IsFailureWithSkipCount")]
    public void MissingExecutionIsFailure()
    {
        var summary = Summary(discovered: 3, executed: 2, passed: 2, failed: 0);

        Assert.False(summary.AccountingConsistent, "discovered != executed must not be consistent");
        Assert.Equal(1, summary.Skipped, "the unexecuted test is reported as skipped");
        Assert.False(summary.Success, "a run that skipped a discovered test fails");
    }

    [Test("Accounting_ZeroDiscovered_IsFailure")]
    public void ZeroDiscoveredIsFailure()
    {
        var summary = new TestRunSummary();
        summary.Discovered = 0;
        summary.Executed = 0;

        Assert.False(summary.AccountingConsistent, "an empty discovery is not a consistent run");
        Assert.False(summary.Success, "an empty discovery must not be reported as a pass");
    }

    [Test("Accounting_FailedTest_IsFailure")]
    public void FailedTestIsFailure()
    {
        var summary = Summary(discovered: 2, executed: 2, passed: 1, failed: 1);

        Assert.True(summary.AccountingConsistent, "both discovered tests were executed and recorded");
        Assert.False(summary.Success, "any failed test fails the run");
    }

    [Test("Accounting_ExecutedBeyondDiscovered_IsInconsistent")]
    public void ExtraExecutionIsInconsistent()
    {
        var summary = Summary(discovered: 1, executed: 2, passed: 2, failed: 0);

        Assert.False(summary.AccountingConsistent, "more results than discovered tests is inconsistent");
        Assert.False(summary.Success, "inconsistent accounting fails the run");
    }

    private static TestRunSummary Summary(int discovered, int executed, int passed, int failed)
    {
        var summary = new TestRunSummary { Discovered = discovered, Executed = executed };
        var total = passed + failed;
        for (var i = 0; i < passed; i++)
        {
            summary.Results.Add(new TestResult($"pass-{i}", true, null, null, TimeSpan.Zero));
        }

        for (var i = 0; i < failed; i++)
        {
            var error = new AssertionException("synthetic failure");
            summary.Results.Add(new TestResult($"fail-{i}", false, error.Message, error, TimeSpan.Zero));
        }

        if (total != executed)
        {
            throw new InvalidOperationException("test helper must create exactly `executed` results");
        }

        return summary;
    }
}
