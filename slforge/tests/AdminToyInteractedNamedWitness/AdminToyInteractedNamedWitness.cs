using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class AdminToyInteractedProbe : Plugin
{
    private string? log;
    private int owner;

    public override void OnEnabled()
    {
        log = Environment.GetEnvironmentVariable("SLFORGE_ADMIN_TOY_41_LOG")
            ?? throw new InvalidOperationException("Missing witness log path.");
        if (!Path.IsPathFullyQualified(log)) throw new InvalidOperationException("Expected an absolute witness path.");
        owner = Environment.CurrentManagedThreadId;
        Subscribe();
        Write("enable");
    }

    public override void OnDisabled() => Write("disable");
    protected abstract void Subscribe();

    protected void Write(string row)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(log!, row + "\n");
    }
}

public sealed class AdminToyInteractedActiveProbe : AdminToyInteractedProbe
{
    protected override void Subscribe() => Events.Facility.AdminToyInteracted(value => Write(FormattableString.Invariant(
        $"typed;41;{value.ConnectionId};{value.NetId};{value.PlayerId};{value.PlayerIncarnation};{value.ToyNetId};{value.ColliderId};{(value.Permitted ? 1 : 0)};{(value.Destroyed ? 1 : 0)}")));
}

public sealed class AdminToyInteractedIdleProbe : AdminToyInteractedProbe
{
    protected override void Subscribe() { }
}
