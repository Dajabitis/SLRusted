using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class Scp049ResurrectionNamedLifecycle : Plugin
{
    private string? logPath;
    private int ownerThread;

    protected string LifecycleRow(string kind) =>
        FormattableString.Invariant($"{kind};{Id};{GetType().Name}");

    public override void OnEnabled()
    {
        logPath = Environment.GetEnvironmentVariable("SLFORGE_SCP049_RESURRECTION_LOG")
            ?? throw new InvalidOperationException("Missing witness log path.");
        ownerThread = Environment.CurrentManagedThreadId;
        Record(LifecycleRow("enable"));
        Enable();
    }

    protected virtual void Enable() { }

    public override void OnDisabled() => Record(LifecycleRow("disable"));

    protected void Record(string row)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("SCP-049 resurrection witness left the owner thread.");
        File.AppendAllText(logPath!, row + "\n");
    }

    protected static string TypedRow(string pluginId, Scp049ResurrectionCompletedEvent value)
    {
        bool complete = value.Doctor.IsComplete && value.Revived.IsComplete &&
            value.Doctor.ConnectionId >= 0 && value.Revived.ConnectionId >= 0 &&
            value.Doctor.ConnectionId != value.Revived.ConnectionId;
        return FormattableString.Invariant(
            $"typed;{pluginId};scp049;{(complete ? 1 : 0)};{Identity(value.Doctor)};{Identity(value.Revived)}");
    }

    private static string Identity(PlayerIncarnationIdentity value) =>
        FormattableString.Invariant($"{value.ConnectionId};{value.NetId};{value.PlayerId};{value.Incarnation}");
}

public sealed class Scp049ResurrectionNamedIdleWitness : Scp049ResurrectionNamedLifecycle
{
}

public sealed class Scp049ResurrectionNamedOffWitness : Scp049ResurrectionNamedLifecycle
{
    protected override void Enable()
    {
        string id = Id;
        var subscription = Events.Scp.Scp049ResurrectionCompleted(value => Record(TypedRow(id, value)));
        subscription.Dispose();
        Record(LifecycleRow("disposed"));
    }
}

public sealed class Scp049ResurrectionNamedWitness : Scp049ResurrectionNamedLifecycle
{
    protected override void Enable()
    {
        string id = Id;
        Events.Scp.Scp049ResurrectionCompleted(value => Record(TypedRow(id, value)));
    }
}
