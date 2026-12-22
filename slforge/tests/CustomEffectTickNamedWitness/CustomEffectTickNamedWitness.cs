using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public class IdleCustomEffectTickNamedWitness : Plugin
{
    private string? log;
    private int owner;

    public override void OnEnabled()
    {
        log = Environment.GetEnvironmentVariable("SLFORGE_CUSTOM_EFFECT_TICK_NAMED_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Mark("enable");
    }

    public override void OnDisabled() => Mark("disable");

    protected void Mark(string row)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(log!, row + "\n");
    }

    protected static string Actor(int conn, uint net, int player, ulong incarnation) =>
        FormattableString.Invariant($"{conn};{net};{player};{incarnation}");

    protected static string Bits(float value) => FormattableString.Invariant($"{BitConverter.SingleToUInt32Bits(value):X8}");
}

public sealed class CustomEffectTickNamedWitness : IdleCustomEffectTickNamedWitness
{
    private IDisposable? tickSubscription;
    private string? mode;
    private bool changed;

    public override void OnEnabled()
    {
        base.OnEnabled();
        mode = Environment.GetEnvironmentVariable("SLFORGE_CUSTOM_EFFECT_TICK_NAMED_CASE") switch
        {
            "add" or "green-add" or "green-off" => "add",
            "dispose" or "green-dispose" => "dispose",
            _ => throw new InvalidOperationException("Wrong active case."),
        };
        if (mode == "dispose")
        {
            tickSubscription = Events.Effect.CustomEffectTicked(OnTick);
            Mark("interest;initial-installed");
        }
        Events.Player.Healed(OnHeal);
        Events.Effect.CustomEffectRemoved(OnRemoved);
    }

    private void OnHeal(PlayerHealedEvent value)
    {
        Mark($"8;{Actor(value.ConnectionId, value.NetId, value.PlayerId, value.PlayerIncarnation)};{Bits(value.Amount)};{Bits(value.HealthAfter)}");
        if (changed) return;
        changed = true;
        if (mode == "add")
        {
            tickSubscription = Events.Effect.CustomEffectTicked(OnTick);
        }
        else
        {
            (tickSubscription ?? throw new InvalidOperationException("Missing initial tick token.")).Dispose();
            tickSubscription = null;
        }
        Mark($"interest;{mode}");
    }

    private void OnTick(CustomEffectTickedEvent value) => Mark(
        FormattableString.Invariant($"77;{Actor(value.ConnectionId, value.NetId, value.PlayerId, value.PlayerIncarnation)};{value.TypeId};{value.InstanceGeneration};{Bits(value.Intensity)};{Bits(value.RemainingSeconds)}"));

    private void OnRemoved(CustomEffectRemovedEvent value) => Mark(
        FormattableString.Invariant($"76;{Actor(value.ConnectionId, value.NetId, value.PlayerId, value.PlayerIncarnation)};{value.TypeId};{value.InstanceGeneration};{(int)value.Cause}"));
}
