using SLForge.Benchmarks.NotRun;

namespace SLForge.Benchmarks.Scheduler;

internal static class Program
{
    public static int Main(string[] args) => NotRunHarness.Run(args, "scheduler", SchedulerTargets.RecordedTypes);
}
