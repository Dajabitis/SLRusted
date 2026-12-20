using System;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class GameEventOfferChecks
{
    internal static void Verify(nint liveToken, bool hasInterestPublisher)
    {
        Events isolated = EventProvider.Create();
        if (EventProvider.OfferGenerator(ref isolated, false, 184) != 0 ||
            EventProvider.OfferFacility(ref isolated, true, 119) != 0 ||
            EventProvider.OfferRound(ref isolated, false, 184) != 0 ||
            EventProvider.OfferArrival(ref isolated, false, 184) != 0 ||
            EventProvider.OfferScp914Post(ref isolated, true, 184) != 184 ||
            isolated.GeneratorStarted != null || isolated.DoorInteracted != null ||
            isolated.RoundStarted != null || isolated.PlayerJoined != null ||
            isolated.Scp914Activated == null || isolated.Scp914KnobChanged == null ||
            isolated.Scp914CycleCompleted == null || isolated.BeforeDamage != null)
            throw new InvalidOperationException("High offer enabled unrelated slots or accepted an incomplete cohort.");
        Events itemOffer = EventProvider.Create();
        if (EventProvider.OfferItemLifecyclePost(ref itemOffer, false, 232) != 0 ||
            itemOffer.ItemUseStarted != null || itemOffer.ItemUseActivated != null ||
            itemOffer.ItemUseCancelled != null || itemOffer.ReloadStarted != null ||
            itemOffer.ReloadCompleted != null || itemOffer.ReloadCancelled != null ||
            itemOffer.Scp914Activated == null)
            throw new InvalidOperationException("Disabled item offer did not mask exactly its own six slots.");
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, FirearmAdsChanged*, int> notify = &GameIngress.FirearmAdsChanged;
        FirearmAdsChanged badRow = default;
        if (notify(0, null) != (int)NotificationStatus.InvalidInput ||
            notify(0, &badRow) != (int)NotificationStatus.HostError ||
            notify(liveToken, &badRow) != (int)NotificationStatus.InvalidInput)
            throw new InvalidOperationException("Null, unknown owner and malformed typed row must stay distinct.");
        delegate* unmanaged[Cdecl]<nint, ItemDropped*, int> drop = &GameIngress.ItemDropped;
        ItemDropped dropped = default;
        if (drop(0, null) != (int)NotificationStatus.InvalidInput ||
            drop(0, &dropped) != (int)NotificationStatus.HostError)
            throw new InvalidOperationException("Bad drop row or unknown owner accepted.");
        dropped.Reason = 10;
        if (drop(liveToken, &dropped) != (int)NotificationStatus.InvalidInput)
            throw new InvalidOperationException("Bad drop reason accepted.");
        byte* buffer = stackalloc byte[240];
        var bytes = new Span<byte>(buffer, 240);
        bytes.Fill(0x5c);
        if (get(liveToken, null, 24) != (int)GameOwnerStatus.InvalidOutput ||
            get(0, buffer, 24) != (int)GameOwnerStatus.UnknownOwner)
            throw new InvalidOperationException("Bad output or unknown host accepted.");
        foreach (nuint size in new nuint[] { 0, 7, 8, 15 })
            if (get(liveToken, buffer, size) != (int)GameOwnerStatus.InvalidOutput)
                throw new InvalidOperationException("Offered prefix without the required slot.");
        CheckCanary(bytes, 0);
        foreach (nuint size in new nuint[] { 16, 23, 24, 31, 32, 40, 47, 48, 55, 56, 64, 88, 95, 96, 112, 119, 120, 143, 144, 159, 160, 183, 184, 192, 231, 232, 240 })
        {
            bytes.Fill(0x5c);
            if (get(liveToken, buffer, size) != (int)GameOwnerStatus.Ok)
                throw new InvalidOperationException("Compatible consumer rejected.");
            // This owner did not opt into the generator cohort: the original prefix is its limit.
            int written = Math.Min((int)size & ~7, 56);
            if (*(uint*)buffer != (uint)written || *(uint*)(buffer + 4) != Events.ContractMajor ||
                *(nint*)(buffer + 8) == 0 || written >= 24 && *(nint*)(buffer + 16) == 0 ||
                written >= 32 && (*(nint*)(buffer + 24) != 0) != hasInterestPublisher ||
                written >= 48 && *(nint*)(buffer + 40) != 0 ||
                written >= 56 && *(nint*)(buffer + 48) == 0)
                throw new InvalidOperationException("Incorrect event slots in produced prefix.");
            CheckCanary(bytes, written);
        }
    }

    private static void CheckCanary(ReadOnlySpan<byte> bytes, int start)
    {
        foreach (byte value in bytes[start..])
            if (value != 0x5c) throw new InvalidOperationException("Wrote outside offered prefix.");
    }
}
