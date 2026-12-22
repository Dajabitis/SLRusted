using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public class IdleConnectionOpeningWitness : Plugin
{
    private string? path;
    private int owner;
    public override void OnEnabled()
    {
        path = Environment.GetEnvironmentVariable("SLFORGE_CONNECTION_OPENING_LOG") ?? throw new InvalidOperationException();
        owner = Environment.CurrentManagedThreadId;
        Mark("enable");
    }
    protected void Mark(string row)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("wrong owner");
        File.AppendAllText(path!, row + "\n");
    }
    public override void OnDisabled() => Mark("disable");
}

public sealed class ConnectionOpeningWitness : IdleConnectionOpeningWitness
{
    private int attempts;
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Server.ConnectionOpening(e =>
        {
            Mark(FormattableString.Invariant($"typed:{e.ConnectionId}:{(e.IsCancelled ? "true" : "false")}"));
            if (e.ConnectionId == 41)
            {
                e.Cancel();
                throw new InvalidOperationException("typed veto rollback");
            }
        });
        Events.Server.ConnectionOpening(e =>
        {
            if (e.ConnectionId == 42 && ++attempts == 1) e.Cancel();
        });
        Events.Server.ConnectionOpening(e =>
        {
            Mark(FormattableString.Invariant($"after:{e.ConnectionId}:{(e.IsCancelled ? "true" : "false")}"));
            if (e.ConnectionId is 41 or 43) e.Cancel();
            if (e.ConnectionId is 41 or 42) throw new InvalidOperationException("after veto rollback");
        });
    }
}
