using System.Globalization;
using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class Scp914OutcomeProbe : Plugin
{
    IDisposable? subscription;

    public override void OnEnabled()
    {
        subscription = Events.Scp.Scp914ItemOutcome(value =>
        {
            // Intentionally format after the unmanaged callback has returned.
            if (!TryPostToOwner(() => Record(value)))
                throw new InvalidOperationException("The SCP-914 probe could not post owner work.");
        });
    }

    void Record(Scp914ItemOutcomeEvent value)
    {
        var source = value.Source;
        var cells = new List<string>
        {
            Number(value.Scene),
            Number((byte)value.Setting),
            string.Join(",", source.Kind.ToString(), Number(source.ItemType), Number(source.Serial),
                Number(source.NetId), source.WasHeld is bool held ? (held ? "1" : "0") : "-"),
            Number(value.Outputs.Count),
        };
        foreach (var output in value.Outputs)
        {
            cells.Add(string.Join(",", output.Kind.ToString(), Number(output.ItemType),
                Number(output.Serial), Number(output.NetId), Position(output.Position),
                Number(output.AmmoRounds), Number(output.Rounds)));
        }
        var data = DataDirectory ?? throw new InvalidOperationException("Missing scoped probe data.");
        Directory.CreateDirectory(data);
        File.AppendAllText(Path.Combine(data, "outcome.tsv"), string.Join("\t", cells) + "\n");
    }

    static string Number(object? number) =>
        Convert.ToString(number, CultureInfo.InvariantCulture) is { Length: > 0 } text ? text : "-";

    static string Position(Vector3? position) => position is { } p
        ? FormattableString.Invariant($"{p.X:R}:{p.Y:R}:{p.Z:R}")
        : "-";

    public override void OnDisabled()
    {
        subscription?.Dispose();
        subscription = null;
    }
}
