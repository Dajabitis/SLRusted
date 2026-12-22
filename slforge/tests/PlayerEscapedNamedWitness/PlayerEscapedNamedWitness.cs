using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class PlayerEscapedNamedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_PLAYER_ESCAPED_NAMED_LOG")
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

public sealed class PlayerEscapedNamedIdleWitness : PlayerEscapedNamedLifecycle { }

public sealed class PlayerEscapedNamedWitness : PlayerEscapedNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Player.Escaped(Record);
    }

    private void Record(PlayerEscapedEvent v) =>
        Append(FormattableString.Invariant($"typed;39;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{(int)v.Scenario};{(int)v.NewRole}"));
}
