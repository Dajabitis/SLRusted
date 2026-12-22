using SLForge.SDK.Events;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

public sealed class Scp049OutcomeProbe : Plugin
{
    readonly List<IDisposable> subscriptions = new(2);

    public override void OnEnabled()
    {
        // Only copied event data crosses dispatch. Resolve players and write receipts in owner context.
        subscriptions.Add(Events.Scp.Scp049ResurrectionCompleted(outcome => Post(() => Record(outcome))));
        subscriptions.Add(Events.Facility.AudioLogPlaybackStarted(outcome => Post(() =>
            Write("audio-log.tsv", FormattableString.Invariant($"audio-log\t{outcome.AudioLogNetId}\n")))));
    }

    void Post(Action record)
    {
        if (!TryPostToOwner(record))
            throw new InvalidOperationException("The outcome fixture could not post owner work.");
    }

    void Record(Scp049ResurrectionCompletedEvent outcome)
    {
        if (!outcome.Doctor.IsComplete || !outcome.Revived.IsComplete ||
            !outcome.Doctor.TryResolve(out var doctor) || !outcome.Revived.TryResolve(out var revived) ||
            doctor.Role.Type != RoleTypeId.Scp049 || revived.Role.Type != RoleTypeId.Scp0492)
            throw new InvalidOperationException("The fixture did not resolve both current roles.");

        Write("resurrection.tsv", $"scp049\t{Identity(outcome.Doctor)}\t{Identity(outcome.Revived)}\n");
    }

    void Write(string file, string row)
    {
        // Test-only receipt in the staged plugin data scope, not production logging.
        var data = DataDirectory ?? throw new InvalidOperationException("Missing scoped fixture storage.");
        Directory.CreateDirectory(data);
        File.AppendAllText(Path.Combine(data, file), row);
    }

    static string Identity(PlayerIncarnationIdentity value) =>
        FormattableString.Invariant($"{value.ConnectionId}\t{value.NetId}\t{value.PlayerId}\t{value.Incarnation}");

    public override void OnDisabled()
    {
        foreach (var subscription in subscriptions)
            subscription.Dispose();
        subscriptions.Clear();
    }
}
