namespace LabApi.Features;

public static class LabApiProperties
{
    /// <summary>The LabAPI version whose names the bridge follows.</summary>
    /// <remarks>A field, not a constant: plugins read it when they run.</remarks>
    public static readonly string CompiledVersion = "2.0.0";

    public static readonly Version CurrentVersion = Version.Parse(CompiledVersion);
}
