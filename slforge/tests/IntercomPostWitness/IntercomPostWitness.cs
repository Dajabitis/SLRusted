using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class IntercomPostLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_INTERCOM_POST_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    protected void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

public sealed class IntercomPostIdleWitness : IntercomPostLifecycle { }

public sealed class IntercomPostWitness : IntercomPostLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.IntercomUsageStarted(v => Record("typed", v));
        Events.IntercomUsageEnded(v => Record("typed", v));
    }

    public override void OnIntercomUsageStarted(IntercomUsageStartedEvent v) => Record("virtual", v);
    public override void OnIntercomUsageEnded(IntercomUsageEndedEvent v) => Record("virtual", v);

    private void Record(string stage, IntercomUsageStartedEvent v) =>
        Append(FormattableString.Invariant($"{stage};46;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation}"));
    private void Record(string stage, IntercomUsageEndedEvent _) => Append($"{stage};47");
}
