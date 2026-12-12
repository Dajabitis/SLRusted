namespace SLForge.SDK;

public sealed record PlayerEvent(int ConnectionId, uint NetId, int PlayerId);

public sealed class BeforeDamageEvent
{
    public const double MaxDamage = 1_000_000;
    public int Victim { get; }
    public int? Attacker { get; }
    public double Damage { get; private set; }
    public bool IsCancelled { get; private set; }

    public BeforeDamageEvent(int victim, int? attacker, double damage, bool cancelled = false)
    {
        Victim = victim;
        Attacker = attacker;
        Damage = damage;
        IsCancelled = cancelled;
    }

    public void SetDamage(double damage)
    {
        if (!double.IsFinite(damage) || damage < 0 || damage > MaxDamage)
            throw new ArgumentOutOfRangeException(nameof(damage));
        Damage = damage;
    }

    public void Cancel() => IsCancelled = true;
}
