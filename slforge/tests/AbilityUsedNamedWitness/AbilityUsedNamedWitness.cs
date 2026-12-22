using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class AbilityUsedNamedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_ABILITY_NAMED_LOG")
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

public sealed class AbilityUsedNamedIdleWitness : AbilityUsedNamedLifecycle { }

public sealed class AbilityUsedNamedWitness : AbilityUsedNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Scp.AbilityUsed(v => Record(v));
    }

    private void Record(AbilityUsedEvent v) =>
        Append(FormattableString.Invariant($"typed;34;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{(int)v.Role};{v.AbilityIndex}"));
}
