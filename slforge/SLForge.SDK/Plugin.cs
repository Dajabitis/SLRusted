namespace SLForge.SDK;

/// <summary>A managed plugin instance. The host calls lifecycle methods serially.</summary>
public abstract class Plugin
{
    public abstract void OnEnabled();
    public abstract void OnDisabled();

    /// <summary>A player was added, possibly before authentication. IDs are not durable handles.</summary>
    public virtual void OnPlayerAdded(PlayerEvent player) { }
    /// <summary>Called after authentication online, or player creation in offline mode.</summary>
    public virtual void OnPlayerJoined(PlayerEvent player) { }
    public virtual void OnPlayerLeaving(PlayerEvent player) { }
    /// <summary>Runs synchronously before the Rust damage pipeline commits.</summary>
    public virtual void OnBeforeDamage(BeforeDamageEvent damage) { }
}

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
