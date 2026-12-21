using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class BeforeDamageWitness : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Hurting(hit =>
        {
            if (hit.Damage == 10) hit.Damage = 8;
            else if (hit.Damage == 37) hit.Damage = 35;
            else if (hit.Damage == 99) hit.IsAllowed = false;
        });
        Events.Player.Hurting(hit =>
        {
            if (hit.Damage != 8) return;
            Console.WriteLine("BEFORE_DAMAGE_TYPED_THROW");
            hit.Damage = 1;
            hit.IsAllowed = false;
            throw new InvalidOperationException("intentional typed rollback");
        });
        Events.Player.Hurting(hit =>
        {
            if (hit.Damage == 8 && hit.IsAllowed)
            {
                Console.WriteLine("BEFORE_DAMAGE_AFTER_TYPED");
                hit.Damage = 5;
            }
            else if (hit.Damage == 35 && !hit.IsAllowed)
            {
                hit.IsAllowed = true; // Must not clear the earlier native veto.
                hit.Damage = 18.5;
            }
            else if (hit.Damage == 99 && !hit.IsAllowed)
            {
                Console.WriteLine("BEFORE_DAMAGE_AFTER_THROW");
                hit.Damage = 2;
                throw new InvalidOperationException("intentional handler rollback");
            }
        });
    }
}

public sealed class IdleBeforeDamageWitness : Plugin { public override void OnEnabled() { } }
