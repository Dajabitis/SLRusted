using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class LocalObservationProbe : Plugin
{
    private string? logPath;
    private int ownerThread;

    public override void OnEnabled()
    {
        logPath = Environment.GetEnvironmentVariable("SLFORGE_LOCAL_OBSERVATIONS_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        ownerThread = Environment.CurrentManagedThreadId;
        Subscribe();
        Write("enable");
    }

    protected abstract void Subscribe();

    public override void OnDisabled() => Write("disable");

    protected void Write(string record)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Wrong witness owner thread.");
        File.AppendAllText(logPath!, record + "\n");
    }

    protected static string Identity(int connection, uint net, int player, ulong incarnation) =>
        FormattableString.Invariant($"{connection};{net};{player};{incarnation}");

    protected static string OptionalIdentity(PlayerIncarnationIdentity? value) =>
        value is { } id ? Identity(id.ConnectionId, id.NetId, id.PlayerId, id.Incarnation) : "-";
}

public sealed class SpectatingObservationProbe : LocalObservationProbe
{
    protected override void Subscribe() => Events.Player.SpectatingTargetChanged(value =>
    {
        var actor = Identity(value.ConnectionId, value.NetId, value.PlayerId, value.PlayerIncarnation);
        var previous = OptionalIdentity(value.PreviousTargetIdentity);
        var current = OptionalIdentity(value.NewTargetIdentity);
        Write(FormattableString.Invariant(
            $"typed;54;{actor};{value.PreviousTargetNetId};{value.NewTargetNetId};{previous};{current}"));
    });
}

public sealed class IdleObservationProbe : LocalObservationProbe
{
    protected override void Subscribe() { }
}
