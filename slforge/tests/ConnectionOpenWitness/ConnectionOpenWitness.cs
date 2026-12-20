using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class ConnectionOpenLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_CONNECTION_OPENED_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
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

public sealed class ConnectionOpenIdleWitness : ConnectionOpenLifecycle { }

public sealed class ConnectionOpenWitness : ConnectionOpenLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.ConnectionOpend(value => Record("typed", value));
    }

    public override void OnConnectionOpend(ConnectionEvent value) => Record("virtual", value);

    private void Record(string kind, ConnectionEvent value) =>
        Append(FormattableString.Invariant($"{kind}:{value.ConnectionId}"));
}
