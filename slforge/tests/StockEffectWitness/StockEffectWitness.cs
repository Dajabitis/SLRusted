using System;
using System.IO;
using System.Collections.Generic;
using System.Text;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class StockEffectLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_STOCK_EFFECT_LOG")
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

public sealed class StockEffectIdleWitness : StockEffectLifecycle { }

public sealed class StockEffectWitness : StockEffectLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.EffectStateChanged(v => Record("typed", v));
    }
    public override void OnEffectStateChanged(EffectStateChangedEvent v) => Record("virtual", v);

    private void Record(string kind, EffectStateChangedEvent v) =>
        Append(FormattableString.Invariant($"{kind};{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{v.EffectName};{v.Intensity};{(v.Enabled ? 1 : 0)}"));
}
