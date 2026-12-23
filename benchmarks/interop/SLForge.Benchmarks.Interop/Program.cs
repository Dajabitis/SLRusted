using SLForge.Benchmarks.NotRun;

namespace SLForge.Benchmarks.Interop;

internal static class Program
{
    public static int Main(string[] args) => NotRunHarness.Run(args, "interop", InteropTargets.RecordedTypes);
}
