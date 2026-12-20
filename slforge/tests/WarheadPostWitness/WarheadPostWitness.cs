using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class WarheadPostLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_WARHEAD_POST_LOG")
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

public sealed class WarheadPostIdleWitness : WarheadPostLifecycle { }

public sealed class WarheadPostWitness : WarheadPostLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.WarheadStarted(v => Record("typed", v));
        Events.WarheadDetonated(v => Record("typed", v));
        Events.WarheadCancelled(v => Record("typed", v));
        Events.WarheadLeverToggled(v => Record("typed", v));
        Events.WarheadPanelUnlocked(v => Record("typed", v));
    }

    public override void OnWarheadStarted(WarheadStartedEvent v) => Record("virtual", v);
    public override void OnWarheadDetonated(WarheadDetonatedEvent v) => Record("virtual", v);
    public override void OnWarheadCancelled(WarheadCancelledEvent v) => Record("virtual", v);
    public override void OnWarheadLeverToggled(WarheadLeverToggledEvent v) => Record("virtual", v);
    public override void OnWarheadPanelUnlocked(WarheadPanelUnlockedEvent v) => Record("virtual", v);

    private void Record(string stage, WarheadStartedEvent v) =>
        Append(FormattableString.Invariant($"{stage};32;{(v.Automatic ? 1 : 0)}"));
    private void Record(string stage, WarheadDetonatedEvent _) => Append($"{stage};33");
    private void Record(string stage, WarheadCancelledEvent v)
    {
        if (v.ActorIdentity is { } actor)
        {
            if (v.ActorConnectionId != actor.ConnectionId) throw new InvalidOperationException("Cancel actor ID differs.");
            Append(FormattableString.Invariant($"{stage};50;{actor.ConnectionId};{actor.NetId};{actor.PlayerId};{actor.Incarnation}"));
        }
        else
        {
            if (v.ActorConnectionId.HasValue || v.TryGetActor(out _)) throw new InvalidOperationException("Actorless cancel resolved a player.");
            Append($"{stage};50;-1;0;0;0");
        }
    }
    private void Record(string stage, WarheadLeverToggledEvent v) =>
        Append(FormattableString.Invariant($"{stage};56;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.PanelNetId};{(v.Enabled ? 1 : 0)}"));
    private void Record(string stage, WarheadPanelUnlockedEvent v) =>
        Append(FormattableString.Invariant($"{stage};69;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.PanelNetId}"));
}
