using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;
using AdsInput = SLForge.Greenfield.Wire.FirearmAdsChanged;

namespace SLForge.Greenfield.Game;

internal static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int FirearmAdsChanged(nint context, AdsInput* input)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        AdsInput value = *input;
        if (value.Connection < 0 || value.Net == 0 || value.Incarnation == 0 || value.Aimed > 1 || value.Reserved != 0)
            return (int)NotificationStatus.InvalidInput;
        if (context == 0) return (int)NotificationStatus.HostError;

        try
        {
            // The native owner lends this exact GCHandle until this call returns; an arbitrary integer is not a handle.
            if (GCHandle.FromIntPtr(context).Target is not GameNotifications notifications)
                return (int)NotificationStatus.HostError;
            var player = new PlayerIncarnationIdentity(value.Connection, value.Net, value.Player, value.Incarnation);
            notifications.FirearmAdsChanged(player, value.Serial, value.ItemType, value.Aimed != 0);
            return (int)NotificationStatus.Ok;
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
