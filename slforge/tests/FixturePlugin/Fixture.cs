using SLForge.SDK;

public sealed class Fixture : Plugin
{
    public override void OnEnabled() => Write("enabled");
    public override void OnDisabled() => Write("disabled");

    static void Write(string text)
    {
        var path = System.Environment.GetEnvironmentVariable("SLFORGE_TEST_LOG");
        if (path is not null) System.IO.File.AppendAllText(path, text + "\n");
    }
}

public sealed class FailingFixture : Plugin
{
    public override void OnEnabled() => throw new System.InvalidOperationException("enable failed");
    public override void OnDisabled() { }
}
