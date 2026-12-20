using System;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class GameEventOfferChecks
{
    internal static void Verify(nint liveToken, bool hasInterestPublisher)
    {
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        delegate* unmanaged[Cdecl]<nint, FirearmAdsChanged*, int> notify = &GameIngress.FirearmAdsChanged;
        FirearmAdsChanged badRow = default;
        if (notify(0, null) != (int)NotificationStatus.InvalidInput ||
            notify(0, &badRow) != (int)NotificationStatus.HostError ||
            notify(liveToken, &badRow) != (int)NotificationStatus.InvalidInput)
            throw new InvalidOperationException("Null, unknown owner and malformed typed row must stay distinct.");
        byte* buffer = stackalloc byte[40];
        var bytes = new Span<byte>(buffer, 40);
        bytes.Fill(0x5c);
        if (get(liveToken, null, 24) != (int)GameOwnerStatus.InvalidOutput ||
            get(0, buffer, 24) != (int)GameOwnerStatus.UnknownOwner)
            throw new InvalidOperationException("Bad output or unknown host accepted.");
        foreach (nuint size in new nuint[] { 0, 7, 8, 15 })
            if (get(liveToken, buffer, size) != (int)GameOwnerStatus.InvalidOutput)
                throw new InvalidOperationException("Offered prefix without the required slot.");
        CheckCanary(bytes, 0);
        foreach (nuint size in new nuint[] { 16, 23, 24, 31, 32, 40 })
        {
            bytes.Fill(0x5c);
            if (get(liveToken, buffer, size) != (int)GameOwnerStatus.Ok)
                throw new InvalidOperationException("Compatible consumer rejected.");
            int written = Math.Min((int)size & ~7, sizeof(Events));
            if (*(uint*)buffer != (uint)written || *(uint*)(buffer + 4) != Events.ContractMajor ||
                *(nint*)(buffer + 8) == 0 || written >= 24 && *(nint*)(buffer + 16) == 0 ||
                written >= 32 && (*(nint*)(buffer + 24) != 0) != hasInterestPublisher)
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
