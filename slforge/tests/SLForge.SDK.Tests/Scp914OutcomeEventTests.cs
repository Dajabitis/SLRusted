using System.Numerics;
using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    static void Scp914OutcomeEventTests()
    {
        var scope = new PluginEventSubscriptions(static _ => throw new InvalidOperationException("Unexpected scheduling"));
        IPluginEvents events = scope;
        var source = new Scp914ItemSource(Scp914ItemSourceKind.InventoryItem, 40, 63, null, true);
        var rows = new Scp914ItemOutput[]
        {
            new(Scp914ItemOutputKind.WorldPickup, 42, 64, 10, new Vector3(1, 2, 3), 0, null),
            new(Scp914ItemOutputKind.InventoryItem, 43, 65, null, null, null, null),
            new(Scp914ItemOutputKind.ReserveAmmo, 44, null, null, null, null, 5),
        };
        var snapshot = rows.ToArray();
        var reports = new List<Scp914ItemOutcomeEvent>();
        using var sub = events.Scp.Scp914ItemOutcome(reports.Add);
        Check(scope.Scp914ItemOutcomeChannel.HasSubscribers, "SCP-914 outcome interest");
        foreach (int count in new[] { 0, 1, 3 })
        {
            var outcome = new Scp914ItemOutcomeEvent(7, Scp914ItemSetting.VeryFine, source, rows.AsSpan(0, count));
            scope.Scp914ItemOutcomeChannel.Dispatch(outcome, error => throw error);
        }
        rows[0] = default;
        Check(reports.Count == 3 && reports.All(e => e.Scene == 7 && e.Setting == Scp914ItemSetting.VeryFine
            && e.Source == source), "SCP-914 scalar source snapshot");
        Check(reports[0].Outputs.Count == 0 && reports[1].Outputs.SequenceEqual(snapshot.Take(1)),
            "SCP-914 zero and one output, not changed by the caller array");
        Check(reports[2].Outputs.SequenceEqual(snapshot), "SCP-914 multiple outputs copied in order");
        var list = (IList<Scp914ItemOutput>)reports[2].Outputs;
        Check(list.IsReadOnly, "SCP-914 downcast remains read-only");
        Expect<NotSupportedException>(() => list[0] = default);
        scope.Clear();
        scope.Scp914ItemOutcomeChannel.Dispatch(reports[2], error => throw error);
        Check(!scope.Scp914ItemOutcomeChannel.HasSubscribers && reports.Count == 3, "Retired scope sees no further SCP-914 outcome");
    }
}
