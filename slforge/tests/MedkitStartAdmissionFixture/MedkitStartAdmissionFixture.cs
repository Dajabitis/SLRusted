using SLForge.SDK.Plugin;

public sealed class MedkitStartAdmissionFixture : Plugin
{
    readonly List<MedkitStartAdmission> calls = [];
    string trace = "";
    bool unavailable;
    bool fail;

    public override void OnEnabled()
    {
        unavailable = Id == "medkit-start-absent";
        fail = Id == "medkit-start-throw";
        if (!unavailable && !fail && Id != "medkit-start-rule")
            throw new InvalidOperationException("Unexpected case for Medkit start fixture.");

        var root = System.Environment.GetEnvironmentVariable("SLFORGE_MEDKIT_START_TRACE")
            ?? throw new InvalidOperationException("Missing isolated fixture evidence directory.");
        trace = Path.Combine(root, Id + ".txt");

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

    MedkitStartDecision Decide(MedkitStartAdmission request)
    {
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
        if (unavailable)
            return;

        try { Patches.Medkit.OnStartAdmission(Decide); }
        catch (InvalidOperationException)
        {
            var lines = calls.Select(request => FormattableString.Invariant(
                $"{request.ConnectionId}:{request.PlayerIncarnation}:{request.Serial}:{request.BleedingIntensity}")
                + (fail ? ":throw" : ""));
            File.WriteAllLines(trace, lines.Append("closed"));
            return;
        }
        throw new InvalidOperationException("Policy registration remained open outside OnEnabled.");
    }
}
