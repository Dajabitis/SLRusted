using SLForge.SDK.Plugin;

namespace SLForge.NamedAdmission.Tests;

// The same source is compiled twice, once against each SDK assembly identity.
public sealed class AdmissionProbe : Plugin
{
    internal const string MarkerVariable = "SLFORGE_NAMED_ADMISSION_MARKER";

    public AdmissionProbe() => Record("constructed");

    public override void OnEnabled() => Record("enabled");

    private static void Record(string phase)
    {
        if (Environment.GetEnvironmentVariable(MarkerVariable) is { } path)
            File.AppendAllLines(path, [phase]);
    }
}
