using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;
using AdsInput = SLForge.Greenfield.Wire.FirearmAdsChanged;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int FirearmAdsChanged(nint context, AdsInput* input)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner))
                return (int)NotificationStatus.HostError;
            try
            {
                AdsInput value = *input;
                if (value.Connection == -1 || value.Net == 0 || value.Incarnation == 0 || value.Aimed > 1 || value.Reserved != 0)
                    return (int)NotificationStatus.InvalidInput;
                var player = new PlayerIncarnationIdentity(value.Connection, value.Net, value.Player, value.Incarnation);
                owner.Notifications.FirearmAdsChanged(player, value.Serial, value.ItemType, value.Aimed != 0);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int RetireGameEvents(nint token)
    {
        try { return (int)ManagedEventOwner.Retire(token); }
        catch (Exception) { return (int)GameOwnerStatus.InternalError; }
    }
}
