using SLForge.SDK.Plugin;

public sealed class MedkitStartAdmissionFixture : Plugin
{
    const string Rejected = "Medkit start admission cannot queue owner work";
    readonly List<MedkitStartAdmission> calls = [];
    string trace = "";
    bool unavailable;
    bool fail;
    bool control;
    bool rejectedWorkRan;

    public override void OnEnabled()
    {
        unavailable = Id == "medkit-start-absent";
        fail = Id == "medkit-start-throw";
        control = Id == "medkit-start-owner-control";
        if (!unavailable && !fail && !control && Id != "medkit-start-rule")
            throw new InvalidOperationException("Unexpected case for Medkit start fixture.");

        var root = System.Environment.GetEnvironmentVariable("SLFORGE_MEDKIT_START_TRACE")
            ?? throw new InvalidOperationException("Missing isolated fixture evidence directory.");
        trace = Path.Combine(root, Id + ".txt");

        if (control)
        {
            if (!TryPostToOwner(() => File.WriteAllText(trace, "outside-admission-ran\n")))
                throw new InvalidOperationException("Normal owner post was rejected.");
            return;
        }

        if (unavailable)
        {
            try { Patches.Medkit.OnStartAdmission(Decide); }
            catch (NotSupportedException)
            {
                File.WriteAllText(trace, "not-supported\n");
                return;
            }
            throw new InvalidOperationException("The unpaired host accepted the optional policy.");
        }

        Patches.Medkit.OnStartAdmission(Decide);
    }

    void UnexpectedOwnerWork() => rejectedWorkRan = true;

    Task UnexpectedAsyncOwnerWork()
    {
        UnexpectedOwnerWork();
        return Task.CompletedTask;
    }

    static void RequireRejection(string operation, Action submit)
    {
        try { submit(); }
        catch (InvalidOperationException e) when (e.Message == Rejected) { return; }
        throw new InvalidOperationException($"{operation} did not reject synchronously.");
    }

    static void RequireFault(string operation, Task submission)
    {
        if (!submission.IsFaulted ||
            submission.Exception?.GetBaseException() is not InvalidOperationException error ||
            error.Message != Rejected)
            throw new InvalidOperationException($"{operation} did not return the admission fault.");
    }

    MedkitStartDecision Decide(MedkitStartAdmission request)
    {
        // Probe only documented queue entry points with harmless callbacks.
        // Actual game/service state is deliberately not configured in this host.
        if (TryPostToOwner(UnexpectedOwnerWork))
            throw new InvalidOperationException("TryPostToOwner accepted work during admission.");
        RequireRejection(nameof(OnServerReady), () => OnServerReady(UnexpectedOwnerWork));
        RequireRejection(nameof(RunOnce), () =>
        {
            using var unexpected = RunOnce(TimeSpan.Zero, UnexpectedOwnerWork);
        });
        RequireFault("RunOnServerAsync(Action)", RunOnServerAsync(UnexpectedOwnerWork));
        RequireFault("RunOnServerAsync(Func<Task>)", RunOnServerAsync(UnexpectedAsyncOwnerWork));

        // Only copied values. Keep trace in memory until the lifecycle phase.
        calls.Add(request);
        if (fail)
            throw new InvalidOperationException("Expected fixture policy exception.");
        return request.BleedingIntensity > 50
            ? MedkitStartDecision.DenyStart
            : MedkitStartDecision.UseVanilla;
    }

    public override void OnDisabled()
    {
        if (unavailable || control)
            return;
        if (rejectedWorkRan)
            throw new InvalidOperationException("Rejected owner work ran.");

        try { Patches.Medkit.OnStartAdmission(Decide); }
        catch (InvalidOperationException)
        {
            var lines = calls.Select(request => FormattableString.Invariant(
                $"{request.ConnectionId}:{request.PlayerIncarnation}:{request.Serial}:{request.BleedingIntensity}")
                + (fail ? ":owner-blocked:throw" : ":owner-blocked"));
            File.WriteAllLines(trace, lines.Append("closed"));
            return;
        }
        throw new InvalidOperationException("Policy registration remained open outside OnEnabled.");
    }
}
