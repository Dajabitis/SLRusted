namespace SLForge.SDK.Events;

/// <summary>
/// Player lifecycle identity as copied IDs. <see cref="PlayerIncarnation"/> distinguishes
/// a reused connection ID from the same player: deferred work must re-check it through
/// <see cref="TryGetPlayer"/> instead of acting on the raw connection ID.
/// </summary>
public sealed record PlayerEvent(int ConnectionId, uint NetId, int PlayerId, ulong PlayerIncarnation)
{
    /// <summary>Resolves this player incarnation, requiring owner-command context.</summary>
    public bool TryGetPlayer(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player))
            return false;
        if (!player.TryReadIncarnation(out var incarnation) || incarnation != PlayerIncarnation)
        {
            player = default;
            return false;
        }
        return true;
    }

    public Player GetPlayer() => TryGetPlayer(out var player) ? player
        : throw new GameEntityUnavailableException(
            $"Player for connection {ConnectionId} is no longer the incarnation reported by this event");
}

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
