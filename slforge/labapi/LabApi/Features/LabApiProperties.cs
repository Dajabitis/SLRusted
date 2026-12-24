namespace LabApi.Features;

public static class LabApiProperties
{
    /// <summary>The LabAPI version whose names the bridge follows.</summary>
    public const string CompiledVersion = "2.0.0";

    public static readonly Version CurrentVersion = Version.Parse(CompiledVersion);
}
