using SLForge.Benchmarks.NotRun;

namespace SLForge.Benchmarks.Event;

internal static class Program
{
    public static int Main(string[] args) => NotRunHarness.Run(args, "event", EventTargets.RecordedTypes);
}
