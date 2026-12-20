using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class HandcuffPostLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_HANDCUFF_POST_LOG")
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

public sealed class HandcuffPostIdleWitness : HandcuffPostLifecycle { }

public sealed class HandcuffPostWitness : HandcuffPostLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.PlayerHandcuffed(v => Record("typed", v));
        Events.PlayerHandcuffsRemoved(v => Record("typed", v));
    }

    public override void OnPlayerHandcuffed(PlayerHandcuffedEvent v) => Record("virtual", v);
    public override void OnPlayerHandcuffsRemoved(PlayerHandcuffsRemovedEvent v) => Record("virtual", v);

    private void Record(string stage, PlayerHandcuffedEvent v)
    {
        string victim = FormattableString.Invariant($"{stage};51;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation}");
        if (v.AttackerIdentity is { } actor)
        {
            if (v.AttackerConnectionId != actor.ConnectionId) throw new InvalidOperationException("Attacker connection disagrees with identity.");
            Append(victim + FormattableString.Invariant($";{actor.ConnectionId};{actor.NetId};{actor.PlayerId};{actor.Incarnation}"));
        }
        else
        {
            if (v.AttackerConnectionId.HasValue || v.TryGetAttacker(out _)) throw new InvalidOperationException("Actorless event resolved an attacker.");
            Append(victim + ";-1;0;0;0");
        }
    }

    private void Record(string stage, PlayerHandcuffsRemovedEvent v) =>
        Append(FormattableString.Invariant($"{stage};52;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{(int)v.Cause}"));
}
