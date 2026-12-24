using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;
using SLForge.SDK.Plugin;

namespace SLForge.Benchmarks.Scheduler;

/// <summary>
/// Real production scheduler types used by the scheduler harness. The NextGen
/// lane invokes the public scheduler, clock and generation APIs. The legacy
/// OwnerSchedule/OwnerQueue types are internal, have no public fixed-clock drain
/// boundary, and are named in the manifest as text rather than referenced here.
/// </summary>
internal static class SchedulerTargets
{
    public static readonly IReadOnlyDictionary<string, string> RecordedTypes =
        new Dictionary<string, string>(StringComparer.Ordinal)
        {
            ["nextGenDeferredScheduler"] = typeof(DeferredScheduler).FullName!,
            ["nextGenGameClock"] = typeof(GameClock).FullName!,
            ["nextGenPluginGeneration"] = typeof(PluginGeneration).FullName!,
            ["nextGenLeaseRegistry"] = typeof(GenerationLeaseRegistry).FullName!,
            ["legacyPlugin"] = typeof(Plugin).FullName!
        };
}
