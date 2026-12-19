namespace SLForge.InProcess;

/// <summary>Source-independent plan; no activation, ALC or filesystem mutation.</summary>
internal static class PluginDiscoveryPlan
{
    internal const int MaxCandidates = 256;
    internal enum Layout { LegacySidecarDirectory, EmbeddedFlatDll }
    internal sealed record Candidate(string Origin, Manifest Manifest, Layout Format);
    internal sealed record Refusal(string Id, string Reason, IReadOnlyList<string> Origins);
    internal sealed record Result(IReadOnlyList<Candidate> Ordered, IReadOnlyList<Refusal> Rejected);

    // All manifests and all candidate source snapshots must be validated before
    // using the plan. Activator must still check actual live dependencies and
    // staged identity: a scheduled activation can fail without blocking siblings.
    internal static Result Create(IReadOnlyList<Candidate> validated, IReadOnlySet<string> alreadyActive)
    {
        ArgumentNullException.ThrowIfNull(validated);
        ArgumentNullException.ThrowIfNull(alreadyActive);
        if (validated.Count > MaxCandidates)
            throw new InvalidDataException("Too many plugin candidates to plan.");
        var active = new HashSet<string>(alreadyActive, StringComparer.Ordinal);
        var pending = new SortedDictionary<string, Candidate>(StringComparer.Ordinal);
        var rejected = new List<Refusal>();
        foreach (var group in validated.GroupBy(candidate => candidate.Manifest.Id, StringComparer.Ordinal)
                     .OrderBy(group => group.Key, StringComparer.Ordinal))
        {
            var candidates = group.OrderBy(c => c.Origin, StringComparer.Ordinal).ToArray();
            if (candidates.Length != 1 || active.Contains(group.Key))
            {
                rejected.Add(new Refusal(group.Key,
                    active.Contains(group.Key) ? "Plugin ID is already active." : "Duplicate plugin ID.",
                    candidates.Select(c => c.Origin).ToArray()));
                continue;
            }
            pending.Add(group.Key, candidates[0]);
        }

        static string[] Dependencies(Candidate candidate) => candidate.Manifest.Dependencies ?? [];
        // Remove missing/blocked dependencies before classifying cycles. A single
        // removal can expose additional missing dependent IDs, so repeat to a fixed point.
        while (true)
        {
            var invalid = pending.Values.Select(candidate => (Candidate: candidate,
                    Missing: Dependencies(candidate).Where(id => !active.Contains(id) && !pending.ContainsKey(id))
                        .OrderBy(id => id, StringComparer.Ordinal).ToArray()))
                .Where(item => item.Missing.Length != 0).ToArray();
            if (invalid.Length == 0) break;
            foreach (var item in invalid)
            {
                pending.Remove(item.Candidate.Manifest.Id);
                rejected.Add(new Refusal(item.Candidate.Manifest.Id,
                    "Missing or rejected dependencies: " + string.Join(", ", item.Missing),
                    [item.Candidate.Origin]));
            }
        }

        var ordered = new List<Candidate>();
        while (pending.Values.FirstOrDefault(candidate => Dependencies(candidate).All(active.Contains)) is { } ready)
        {
            pending.Remove(ready.Manifest.Id);
            ordered.Add(ready);
            active.Add(ready.Manifest.Id);
        }

        foreach (var candidate in pending.Values)
        {
            var target = candidate.Manifest.Id;
            var seen = new HashSet<string>(StringComparer.Ordinal);
            var visit = new Stack<string>(Dependencies(candidate));
            bool onCycle = false;
            while (visit.TryPop(out var id))
            {
                if (id == target) { onCycle = true; break; }
                if (!seen.Add(id) || !pending.TryGetValue(id, out var next))
                    continue;
                foreach (var dependency in Dependencies(next))
                    visit.Push(dependency);
            }
            rejected.Add(new Refusal(target, onCycle ? "Cyclic plugin dependencies." :
                "Plugin depends on a cyclic graph.", [candidate.Origin]));
        }
        return new Result(ordered, rejected);
    }
}
