using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class FirearmFireLifecycle : Plugin
{
    private string? log;
    private int owner;

    public override void OnEnabled()
    {
        log = Environment.GetEnvironmentVariable("SLFORGE_FIREARM_FIRE_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        if (!Path.IsPathFullyQualified(log))
            throw new InvalidOperationException("Expected an absolute witness path.");
        owner = Environment.CurrentManagedThreadId;
        Write("enable");
    }

    public override void OnDisabled() => Write("disable");

    protected void Write(string row)
    {
        if (Environment.CurrentManagedThreadId != owner)
            throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(log!, row + "\n");
    }
}

public sealed class FirearmFireNamedWitness : FirearmFireLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Firearm.ShotFired(OnShot);
        Events.Firearm.DryFired(OnDry);
    }

    private void OnShot(ShotFiredEvent v) =>
        Write(FormattableString.Invariant($"typed;shot;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType};{(int)v.AmmoType};{v.Bullets}"));

    private void OnDry(DryFiredEvent v) =>
        Write(FormattableString.Invariant($"typed;dry;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.Serial};{(int)v.ItemType}"));
}

public sealed class FirearmFireNamedIdleWitness : FirearmFireLifecycle { }
