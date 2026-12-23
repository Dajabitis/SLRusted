using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;
using EventBus = SLForge.NextGen.Runtime.Events.EventBus;

namespace SLForge.Benchmarks.Event;

/// <summary>
/// Real production event types used by the event harness. The NextGen lane
/// measures through these public types. The legacy type identities are recorded
/// only; the legacy lane has no supported standalone dispatch boundary.
/// </summary>
internal static class EventTargets
{
    public static readonly IReadOnlyDictionary<string, string> RecordedTypes =
        new Dictionary<string, string>(StringComparer.Ordinal)
        {
            ["nextGenEventBus"] = typeof(EventBus).FullName!,
            ["nextGenEventOwner"] = typeof(EventOwner).FullName!,
            ["nextGenBeforeDamageArgs"] = typeof(BeforeDamageArgs).FullName!,
            ["nextGenAfterDamageArgs"] = typeof(AfterDamageArgs).FullName!,
            ["nextGenBeforeDamageBridge"] = typeof(ProposalOnlyBeforeDamageBridge).FullName!,
            ["legacyPluginSubscriptions"] = typeof(PlayerSubscriptions).FullName!,
            ["legacyPlugin"] = typeof(Plugin).FullName!
        };
}
