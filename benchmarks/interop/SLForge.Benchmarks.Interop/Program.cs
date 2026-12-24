namespace SLForge.Benchmarks.Interop;

internal static class Program
{
    public static int Main(string[] args) => InteropMeasurement.Run(args, InteropTargets.RecordedTypes);
}
