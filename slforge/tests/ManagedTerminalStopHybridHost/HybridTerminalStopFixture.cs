namespace SLForge.InProcess;

// Only compiled into the standalone test HostCase, not the normal host project.
internal static class HybridTerminalStopFixture
{
    static bool injected;

    internal static void FailFirst()
    {
        if (injected) return;
        injected = true;
        throw new InvalidOperationException("Ordinary test-local cleanup error.");
    }

    internal static void Record(string outcome, string step)
    {
        var path = System.Environment.GetEnvironmentVariable("SLFORGE_TERMINAL_STOP_TRACE")
            ?? throw new InvalidOperationException("Missing terminal fixture trace location.");
        File.AppendAllLines(path, [$"{outcome}:{step}"]);
    }
}
