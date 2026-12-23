using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;
using EventBus = SLForge.NextGen.Runtime.Events.EventBus;

namespace SLForge.Benchmarks.Event;

/// <summary>
/// Real production event types named by the event cases. These are recorded as
/// type identities only; no subscription is created and no dispatch is invoked
/// by the prepared NOT COMPARABLE path.
/// </summary>
internal static class EventTargets
{
    public static readonly IReadOnlyDictionary<string, string> RecordedTypes =
        new Dictionary<string, string>(StringComparer.Ordinal)
        {
            ["nextGenEventBus"] = typeof(EventBus).FullName!,
            ["nextGenBeforeDamageArgs"] = typeof(BeforeDamageArgs).FullName!,
            ["nextGenAfterDamageArgs"] = typeof(AfterDamageArgs).FullName!,
            ["legacyPluginSubscriptions"] = typeof(PlayerSubscriptions).FullName!,
            ["legacyPlugin"] = typeof(Plugin).FullName!
        };
}
