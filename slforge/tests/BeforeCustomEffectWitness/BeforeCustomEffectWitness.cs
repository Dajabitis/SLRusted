using SLForge.SDK.Events;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Plugin;

public class IdleBeforeCustomEffectWitness : Plugin
{
    private string? file;
    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_BEFORE_CUSTOM_EFFECT_LOG")
            ?? throw new InvalidOperationException("missing witness log");
        Mark("enable");
    }
    public override void OnDisabled() => Mark("disable");
    protected void Mark(string row) => File.AppendAllText(file!, row + "\n");
}

public sealed class BeforeCustomEffectWitness : IdleBeforeCustomEffectWitness
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Effect.BeforeCustomEffectApplied(e =>
        {
            Mark(FormattableString.Invariant($"typed;{e.ConnectionId};{e.NetId};{e.PlayerId};{e.PlayerIncarnation};{e.TypeId};{e.Intensity};{e.IsCancelled}"));
            if (e.Intensity == 2)
            {
                try { Mark($"TryGetPlayer:{e.TryGetPlayer(out _)}"); }
                catch (GameApiUnavailableException) { Mark("TryGetPlayer:denied"); }
                try { _ = e.GetPlayer(); Mark("GetPlayer:resolved"); }
                catch (GameApiUnavailableException) { Mark("GetPlayer:denied"); }
                e.SetIntensity(20); e.SetDurationSeconds(2); e.SetHealPerSecond(6);
            }
            else if (e.Intensity == 3) { e.SetHealPerSecond(7); e.Cancel(); }
            else if (e.Intensity == 4) e.SetDurationSeconds(3);
        }, 10);
        Events.Effect.BeforeCustomEffectApplied(e =>
        {
            if (e.Intensity != 20) return;
            Mark("typed-throw");
            e.SetIntensity(31); e.Cancel();
            throw new InvalidOperationException("test typed rollback");
        });
        Events.Effect.BeforeCustomEffectApplied(e =>
        {
            Mark(FormattableString.Invariant($"after;{e.Intensity};{e.IsCancelled}"));
            if (e.Intensity == 20 && !e.IsCancelled) e.SetHealPerSecond(8);
            if (e.Intensity == 3)
            {
                e.SetDurationSeconds(20);
                Mark("after-throw");
                throw new InvalidOperationException("test handler rollback");
            }
        });
    }
}
