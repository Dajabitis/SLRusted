using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    // The trusted native consumer supplies writable storage of exactly 'capacity' bytes.
    // The immutable table is copied; no provider buffer or managed object pointer escapes.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int GetGameEvents(nint token, void* output, nuint capacity)
    {
        try
        {
            GameOwnerStatus admission = ManagedEventOwner.Lookup(token, out var owner);
            if (admission != GameOwnerStatus.Ok) return (int)admission;
            if (!owner!.ReadyForEvents) return (int)GameOwnerStatus.BusyRetiring;
            if (RuntimeInformation.ProcessArchitecture != Architecture.X64 || !BitConverter.IsLittleEndian)
                return (int)GameOwnerStatus.InternalError;
            if (output == null || capacity < 8) return (int)GameOwnerStatus.InvalidOutput;

            Events advertised = EventProvider.Create();
            nuint bound = 56;
            static nuint Max(nuint a, nuint b) => a > b ? a : b;
            bound = Max(bound, EventProvider.OfferGenerator(ref advertised, owner.IsRouteEnabled(GameRouteOptions.GeneratorCohort), capacity));
            bound = Max(bound, EventProvider.OfferFacility(ref advertised, owner.IsRouteEnabled(GameRouteOptions.FacilityCohort), capacity));
            bound = Max(bound, EventProvider.OfferRound(ref advertised, owner.IsRouteEnabled(GameRouteOptions.RoundCohort), capacity));
            bound = Max(bound, EventProvider.OfferArrival(ref advertised, owner.IsRouteEnabled(GameRouteOptions.Arrival), capacity));
            bound = Max(bound, EventProvider.OfferScp914Post(ref advertised, owner.IsRouteEnabled(GameRouteOptions.Scp914Post), capacity));
            bound = Max(bound, EventProvider.OfferItemLifecyclePost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.ItemLifecyclePost), capacity));
            bound = Max(bound, EventProvider.OfferPocketPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.PocketPost), capacity));
            if (owner.IsRouteEnabled(GameRouteOptions.ConnectionOpening) && capacity >= 264)
            {
                advertised.ConnectionOpening = &ConnectionOpening;
                bound = Max(bound, 264);
            }
            bound = Max(bound, EventProvider.OfferInventoryStatePost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.InventoryStatePost), capacity));
            bound = Max(bound, EventProvider.OfferItemUseCompleted(ref advertised, owner.IsRouteEnabled(GameRouteOptions.ItemUseCompleted), capacity));
            if (owner.IsRouteEnabled(GameRouteOptions.BeforeCustomEffect) && capacity >= 304)
            {
                advertised.BeforeCustomEffectApplied = &BeforeCustomEffectApplied;
                bound = Max(bound, 304);
            }
            bound = Max(bound, EventProvider.OfferWarheadPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.WarheadPost), capacity));
            bound = Max(bound, EventProvider.OfferIntercomPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.IntercomPost), capacity));
            bound = Max(bound, EventProvider.OfferCustomEffectPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.CustomEffectPost), capacity));
            bound = Max(bound, EventProvider.OfferPlayerOutcomePost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.PlayerOutcomePost), capacity));
            bound = Max(bound, EventProvider.OfferVoiceObservations(ref advertised, owner.IsRouteEnabled(GameRouteOptions.VoiceObservations), capacity));
            bound = Max(bound, EventProvider.OfferFirearmFirePost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.FirearmFirePost), capacity));
            bound = Max(bound, EventProvider.OfferThrownGrenadePost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.ThrownGrenadePost), capacity));
            bound = Max(bound, EventProvider.OfferLocalObservationsPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.LocalObservationsPost), capacity));
            bound = Max(bound, EventProvider.OfferRoundObservations(ref advertised, owner.IsRouteEnabled(GameRouteOptions.RoundObservations), capacity));
            bound = Max(bound, EventProvider.OfferPlayerTransitions(ref advertised, owner.IsRouteEnabled(GameRouteOptions.PlayerTransitions), capacity));
            bound = Max(bound, EventProvider.OfferSessionObservations(ref advertised, owner.IsRouteEnabled(GameRouteOptions.SessionObservations), capacity));
            bound = Max(bound, EventProvider.OfferPlayerLeaving(ref advertised, owner.IsRouteEnabled(GameRouteOptions.PlayerLeaving), capacity));
            bound = Max(bound, EventProvider.OfferConnectionStatePost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.ConnectionStatePost), capacity));
            bound = Max(bound, EventProvider.OfferStockEffectState(ref advertised, owner.IsRouteEnabled(GameRouteOptions.StockEffectState), capacity));
            bound = Max(bound, EventProvider.OfferHandcuffPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.HandcuffPost), capacity));
            if (owner.IsRouteEnabled(GameRouteOptions.BeforeRoleChange) && capacity >= 584)
            {
                advertised.BeforeRoleChange = &BeforeRoleChange;
                bound = Max(bound, 584);
            }
            bound = Max(bound, EventProvider.OfferStockItemPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.StockItemPost), capacity));
            bound = Max(bound, EventProvider.OfferCassieRadioPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.CassieRadioPost), capacity));
            bound = Max(bound, EventProvider.OfferScp049ResurrectionPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.Scp049ResurrectionPost), capacity));
            bound = Max(bound, EventProvider.OfferScp914ItemOutcome(ref advertised, owner.IsRouteEnabled(GameRouteOptions.Scp914ItemOutcome), capacity));
            bound = Max(bound, EventProvider.OfferFacilityPropsPost(ref advertised, owner.IsRouteEnabled(GameRouteOptions.FacilityPropsPost), capacity));
            bound = Max(bound, EventProvider.OfferCustomEffectTick(ref advertised, owner.IsRouteEnabled(GameRouteOptions.CustomEffectTick), capacity));
            // Appended optional callbacks: only present when the older table's bytes
            // cover the new tail. An older host never sees them and keeps the old path.
            // Both rows belong to NextGen; with NextGen OFF neither is offered, so the
            // legacy path remains byte-for-byte unchanged even when the private route
            // env flags are set. EventProvider.Create's dynamic default is cleared here
            // before the gate because only this host decides what is advertised.
            advertised.AfterDamage = null;
            if (capacity >= 688 && owner.NextGenBeforeDamageEnabled)
            {
                if (owner.IsRouteEnabled(GameRouteOptions.BeforeDamage))
                {
                    advertised.BeforeDamageWithId = &BeforeDamageWithId;
                    bound = Max(bound, 688);
                }
                if (owner.NextGenAfterDamageEnabled)
                {
                    advertised.AfterDamage = &AfterDamage;
                    bound = Max(bound, 688);
                }
            }
            int used = (int)(capacity < bound ? capacity : bound);
            used -= used % sizeof(nint);
            if (owner.IsRouteEnabled(GameRouteOptions.BeforeDamage) && used >= 56) advertised.BeforeDamage = &BeforeDamage;
            if (owner.EventInterest is null) advertised.PlayerHealed = null;
            Events prefix = default;
            Buffer.MemoryCopy(&advertised, &prefix, (long)sizeof(Events), (long)used);
            if (!prefix.HasRequired) return (int)GameOwnerStatus.InvalidOutput;
            prefix.Bytes = (uint)used;
            Buffer.MemoryCopy(&prefix, output, (long)used, (long)used);
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception) { return (int)GameOwnerStatus.InternalError; }
    }
}
