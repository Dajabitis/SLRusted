using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class Scp914OutcomeLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_SCP914_OUTCOME_LOG")
            ?? throw new InvalidOperationException("Missing witness log path.");
        owner = Environment.CurrentManagedThreadId;
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    protected void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner)
            throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

// Active generation without any typed SCP-914 item outcome subscription.
public sealed class Scp914OutcomeIdleWitness : Scp914OutcomeLifecycle { }

// Explicitly disposes the typed subscription before any game conversion runs.
public sealed class Scp914OutcomeOffWitness : Scp914OutcomeLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        using (Events.Scp.Scp914ItemOutcome(_ => throw new InvalidOperationException(
            "A disposed SCP-914 item outcome subscription received a callback.")))
        {
        }
        Append("off");
    }
}

public sealed class Scp914OutcomeWitness : Scp914OutcomeLifecycle
{
    private Scp914ItemOutcomeEvent? first;
    private string? firstBody;

    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Scp.Scp914ItemOutcome(value =>
        {
            // Keep the copied event and format it only after the native callback returned.
            first ??= value;
            if (!TryPostToOwner(() => Record(value)))
                throw new InvalidOperationException("The SCP-914 outcome witness could not post owner work.");
        });
    }

    public override void OnDisabled()
    {
        if (first is not null && firstBody is not null && Body(first) != firstBody)
            throw new InvalidOperationException(
                "The copied SCP-914 outcome changed after its native callback returned.");
        base.OnDisabled();
    }

    private void Record(Scp914ItemOutcomeEvent value)
    {
        string body = Body(value);
        firstBody ??= body;
        Append("typed;" + body);
    }

    // One TSV row. Position is encoded as single-precision bit patterns so the
    // comparison is culture-independent and lossless.
    internal static string Body(Scp914ItemOutcomeEvent value)
    {
        Scp914ItemSource source = value.Source;
        var cells = new List<string>
        {
            Number(value.Scene),
            Number((byte)value.Setting),
            string.Join(",", source.Kind.ToString(), Number(source.ItemType), Number(source.Serial),
                Number(source.NetId), source.WasHeld is bool held ? (held ? "1" : "0") : "-"),
            Number(value.Outputs.Count),
        };
        foreach (Scp914ItemOutput output in value.Outputs)
        {
            cells.Add(string.Join(",", output.Kind.ToString(), Number(output.ItemType),
                Number(output.Serial), Number(output.NetId), Position(output.Position),
                Number(output.AmmoRounds), Number(output.Rounds)));
        }
        return string.Join("\t", cells);
    }

    private static string Number(object? number) =>
        Convert.ToString(number, CultureInfo.InvariantCulture) is { Length: > 0 } text ? text : "-";

    private static string Position(Vector3? position)
    {
        if (!position.HasValue) return "-";
        Vector3 p = position.Value;
        int x = BitConverter.SingleToInt32Bits(p.X);
        int y = BitConverter.SingleToInt32Bits(p.Y);
        int z = BitConverter.SingleToInt32Bits(p.Z);
        return FormattableString.Invariant($"{x:x8}:{y:x8}:{z:x8}");
    }
}
