using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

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
            bound = Max(bound, EventProvider.OfferGenerator(ref advertised, owner.GeneratorCohortEnabled, capacity));
            bound = Max(bound, EventProvider.OfferFacility(ref advertised, owner.FacilityCohortEnabled, capacity));
            bound = Max(bound, EventProvider.OfferRound(ref advertised, owner.RoundCohortEnabled, capacity));
            bound = Max(bound, EventProvider.OfferArrival(ref advertised, owner.ArrivalEnabled, capacity));
            bound = Max(bound, EventProvider.OfferScp914Post(ref advertised, owner.Scp914PostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferItemLifecyclePost(ref advertised, owner.ItemLifecyclePostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferPocketPost(ref advertised, owner.PocketPostEnabled, capacity));
            if (owner.ConnectionOpeningEnabled && capacity >= 264)
            {
                advertised.ConnectionOpening = &ConnectionOpening;
                bound = Max(bound, 264);
            }
            bound = Max(bound, EventProvider.OfferInventoryStatePost(ref advertised, owner.InventoryStatePostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferItemUseCompleted(ref advertised, owner.ItemUseCompletedEnabled, capacity));
            if (owner.BeforeCustomEffectEnabled && capacity >= 304)
            {
                advertised.BeforeCustomEffectApplied = &BeforeCustomEffectApplied;
                bound = Max(bound, 304);
            }
            bound = Max(bound, EventProvider.OfferWarheadPost(ref advertised, owner.WarheadPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferIntercomPost(ref advertised, owner.IntercomPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferCustomEffectPost(ref advertised, owner.CustomEffectPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferPlayerOutcomePost(ref advertised, owner.PlayerOutcomePostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferVoiceObservations(ref advertised, owner.VoiceObservationsEnabled, capacity));
            bound = Max(bound, EventProvider.OfferFirearmFirePost(ref advertised, owner.FirearmFirePostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferThrownGrenadePost(ref advertised, owner.ThrownGrenadePostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferLocalObservationsPost(ref advertised, owner.LocalObservationsPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferRoundObservations(ref advertised, owner.RoundObservationsEnabled, capacity));
            bound = Max(bound, EventProvider.OfferPlayerTransitions(ref advertised, owner.PlayerTransitionsEnabled, capacity));
            bound = Max(bound, EventProvider.OfferSessionObservations(ref advertised, owner.SessionObservationsEnabled, capacity));
            bound = Max(bound, EventProvider.OfferPlayerLeaving(ref advertised, owner.PlayerLeavingEnabled, capacity));
            bound = Max(bound, EventProvider.OfferConnectionStatePost(ref advertised, owner.ConnectionStatePostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferStockEffectState(ref advertised, owner.StockEffectStateEnabled, capacity));
            bound = Max(bound, EventProvider.OfferHandcuffPost(ref advertised, owner.HandcuffPostEnabled, capacity));
            if (owner.BeforeRoleChangeEnabled && capacity >= 584)
            {
                advertised.BeforeRoleChange = &BeforeRoleChange;
                bound = Max(bound, 584);
            }
            bound = Max(bound, EventProvider.OfferStockItemPost(ref advertised, owner.StockItemPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferCassieRadioPost(ref advertised, owner.CassieRadioPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferScp049ResurrectionPost(ref advertised, owner.Scp049ResurrectionPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferScp914ItemOutcome(ref advertised, owner.Scp914ItemOutcomeEnabled, capacity));
            bound = Max(bound, EventProvider.OfferFacilityPropsPost(ref advertised, owner.FacilityPropsPostEnabled, capacity));
            bound = Max(bound, EventProvider.OfferCustomEffectTick(ref advertised, owner.CustomEffectTickEnabled, capacity));
            int used = (int)(capacity < bound ? capacity : bound);
            used -= used % sizeof(nint);
            if (owner.BeforeDamageEnabled && used >= 56) advertised.BeforeDamage = &BeforeDamage;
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
