using SLForge.SDK.Events;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

public sealed class Scp049OutcomeProbe : Plugin
{
    IDisposable? subscription;

    public override void OnEnabled()
    {
        subscription = Events.Scp049ResurrectionCompleted(outcome =>
        {
            // The event only gives copied identities; resolve them in owner context.
            if (!TryPostToOwner(() => Record(outcome)))
                throw new InvalidOperationException("The outcome fixture could not post owner work.");
        });
    }

    void Record(Scp049ResurrectionCompletedEvent outcome)
    {
        if (!outcome.Doctor.IsComplete || !outcome.Revived.IsComplete ||
            !outcome.Doctor.TryResolve(out var doctor) || !outcome.Revived.TryResolve(out var revived) ||
            doctor.Role.Type != RoleTypeId.Scp049 || revived.Role.Type != RoleTypeId.Scp0492)
            throw new InvalidOperationException("The fixture did not resolve both current roles.");

        // Test-only receipt in the staged plugin data scope, not production logging.
        var data = DataDirectory ?? throw new InvalidOperationException("Missing scoped fixture storage.");
        Directory.CreateDirectory(data);
        File.AppendAllText(Path.Combine(data, "resurrection.tsv"),
            $"scp049\t{Identity(outcome.Doctor)}\t{Identity(outcome.Revived)}\n");
    }

    static string Identity(PlayerIncarnationIdentity value) =>
        FormattableString.Invariant($"{value.ConnectionId}\t{value.NetId}\t{value.PlayerId}\t{value.Incarnation}");

    public override void OnDisabled()
    {
        subscription?.Dispose();
        subscription = null;
    }
}
