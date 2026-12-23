namespace SLForge.Benchmarks.Event;

internal static class Program
{
    public static int Main(string[] args) => EventMeasurement.Run(args, EventTargets.RecordedTypes);
}
