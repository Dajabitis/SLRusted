using System;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

// Linked into the SDK-only driver as well as FixturePlugin. One registered
// plugin with n subscriptions, not n plugin loads or n unmanaged transitions.
public sealed class DamageCostProbe : Plugin
{
    long mark, empty;
    int thread;

    public override void OnEnabled()
    {
        if (Id.Length != 10 || Id[6] != '-' || !int.TryParse(Id.AsSpan(7), out int n)
            || n is not (0 or 1 or 10 or 100)) throw new InvalidOperationException(Id);
        Events.Player.Added(ObservePlayer);
        Register(n, Id.StartsWith("facade", StringComparison.Ordinal));
    }

    public void Register(int n, bool facade)
    {
        for (int i = 0; i < n; ++i)
        {
#if !SLFORGE_BASELINE_21
            if (facade)
            {
                Events.Player.Hurting(static ev => { if (ev.Damage > 0) ev.Damage += 1; });
                continue;
            }
#endif
            if (facade) throw new NotSupportedException();
            Events.Player.Hurting(static ev => { if (ev.Damage > 0) ev.SetDamage(ev.Damage + 1); });
        }
    }

    // Unrelated marker events bracket a separate, untimed block. Subtract
    // adjacent empty markers to exclude the marker's own managed allocations.
    private void ObservePlayer(PlayerEvent player)
    {
        var current = GC.GetAllocatedBytesForCurrentThread();
        var id = Environment.CurrentManagedThreadId;
        if (player.ConnectionId == 11) { thread = id; mark = current; return; }
        if (thread != id) throw new InvalidOperationException("Owner changed");
        if (player.ConnectionId == 12) empty = current - mark;
        if (player.ConnectionId == 13) mark = current;
        if (player.ConnectionId == 14)
        {
            long delta = checked(current - mark - empty);
            Console.WriteLine(FormattableString.Invariant(
                $"SLFORGE_GC id={Id} measured={delta} empty={empty}"));
        }
    }

    public override void OnDisabled() { }
}
