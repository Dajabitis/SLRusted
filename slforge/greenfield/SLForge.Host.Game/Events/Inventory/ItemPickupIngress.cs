using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using PickupInput = SLForge.Greenfield.Wire.ItemPickedUp;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemPickedUp(nint context, PickupInput* input)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                PickupInput value = *input;
                if (value.ConnectionId == -1 || value.Serial > ushort.MaxValue || value.PreviousSerial > ushort.MaxValue ||
                    value.FromLocker is not (0 or 1) || value.Source is < 0 or > 3 || value.Reason is < 0 or > 9 ||
                    value.Cause is < 0 or > 4)
                    return (int)NotificationStatus.InvalidInput;
                var player = new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
                owner.Notifications.ItemPickedUp(player, value.Serial, (ItemTypeId)value.ItemType, value.PickupNetId,
                    value.FromLocker != 0, (ItemPickupSource)value.Source);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
