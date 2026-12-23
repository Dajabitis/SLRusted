using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;
using SLForge.SDK.Plugin;

namespace SLForge.Benchmarks.Scheduler;

/// <summary>
/// Real production scheduler types named by the scheduler cases. These are
/// recorded as type identities only; no schedule, tick or unload is invoked
/// by the prepared NOT COMPARABLE path. Legacy OwnerSchedule/OwnerQueue are
/// internal and are named in the manifest as text, not referenced here.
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
