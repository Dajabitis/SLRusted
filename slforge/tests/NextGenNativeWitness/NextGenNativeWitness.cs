using System.Text.Json;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

/// <summary>
/// Q-05 native ON witness fixture. It registers a NextGen pre-damage handler and
/// an after-damage observer through the host-published
/// <see cref="INextGenPluginRegistration"/> service, then keeps an authentic legacy
/// Hurting subscriber. It does not discover the host, bridge, event bus or
/// generation by reflection; the host binds both registrations to this plugin's
/// generation and retires them with it.
/// </summary>
public sealed class NextGenNativeWitness : Plugin
{
    private static long sequence;

    public override void OnEnabled()
    {
        try
        {
            INextGenPluginRegistration nextGen = Context.Services.Get<INextGenPluginRegistration>();
            if (!nextGen.BeforeDamageAvailable)
                throw new InvalidOperationException(
                    "Q-05 requires the host-published NextGen BeforeDamage route.");
            if (!nextGen.AfterDamageAvailable)
                throw new InvalidOperationException(
                    "Q-05 requires the host-published NextGen AfterDamage route.");

            Events.Player.Hurting(hit =>
            {
                double seen = hit.Damage;
                if (Math.Abs(seen - 10f) <= 1e-4f)
                {
                    Emit(new { phase = "legacy-unexpected", seed = seen, seq = Next() });
                    return;
                }
                if (Math.Abs(seen - 8f) > 1e-4f) return;
                hit.Damage = 5f;
                Emit(new { phase = "legacy", seed = 8.0, next = 5.0, seq = Next() });
            });

            _ = nextGen.RegisterBeforeDamage(OnPre, 0, "q05-nextgen-pre");
            _ = nextGen.RegisterAfterDamage(OnPost, 0, "q05-nextgen-after");

            // The verifier requires this marker. It is emitted only after both
            // handlers were accepted by the supported plugin registration service.
            Emit(new
            {
                phase = "registration",
                api = "SLForge.NextGen.Runtime.Hosting.INextGenPluginRegistration",
                before = nextGen.BeforeDamageAvailable,
                after = nextGen.AfterDamageAvailable,
                seq = Next(),
            });
            Emit(new { phase = "ready", nextGen = true, after = true, seq = Next() });
        }
        catch (Exception ex)
        {
            Emit(new { phase = "error", detail = ex.ToString() });
            throw;
        }
    }

    private static void OnPre(BeforeDamageArgs args)
    {
        try
        {
            if (Math.Abs(args.OriginalAmount - 10.0) > 1e-9 || Math.Abs(args.Amount - 10.0) > 1e-9) return;
            args.Amount = 8.0;
            Emit(new { phase = "pre", damageId = args.DamageId, original = args.OriginalAmount, next = 8.0, seq = Next() });
        }
        catch (Exception ex)
        {
            Emit(new { phase = "error", detail = ex.ToString() });
            throw;
        }
    }

    private static void OnPost(AfterDamageArgs args)
    {
        try
        {
            Emit(new
            {
                phase = "post",
                damageId = args.DamageId,
                original = args.OriginalAmount,
                applied = args.AppliedAmount,
                seq = Next(),
            });
        }
        catch (Exception ex)
        {
            Emit(new { phase = "error", detail = ex.ToString() });
            throw;
        }
    }

    private static long Next() => Interlocked.Increment(ref sequence);

    private static void Emit(object payload) =>
        Console.WriteLine("SLFORGE_NEXTGEN_Q05_MANAGED=" + JsonSerializer.Serialize(payload));
}
