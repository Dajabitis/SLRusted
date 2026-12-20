using System;
using System.IO;
using System.Collections.Generic;
using System.Text;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class CustomEffectPostLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_CUSTOM_EFFECT_POST_LOG")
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

public sealed class CustomEffectPostIdle : CustomEffectPostLifecycle { }

public sealed class CustomEffectPostWitness : CustomEffectPostLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.CustomEffectApplied(v => Record("typed", v));
        Events.CustomEffectRemoved(v => Record("typed", v));
    }
    public override void OnCustomEffectApplied(CustomEffectAppliedEvent v) => Record("virtual", v);
    public override void OnCustomEffectRemoved(CustomEffectRemovedEvent v) => Record("virtual", v);
    private void Record(string stage, CustomEffectAppliedEvent v) =>
        Append(FormattableString.Invariant($"{stage};75;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.TypeId};{v.InstanceGeneration};{v.Intensity};{v.DurationSeconds}"));
    private void Record(string stage, CustomEffectRemovedEvent v) =>
        Append(FormattableString.Invariant($"{stage};76;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.TypeId};{v.InstanceGeneration};{(int)v.Cause}"));
}
