namespace SLForge.Benchmarks.Scheduler;

internal static class Program
{
    public static int Main(string[] args) => SchedulerMeasurement.Run(args, SchedulerTargets.RecordedTypes);
}
