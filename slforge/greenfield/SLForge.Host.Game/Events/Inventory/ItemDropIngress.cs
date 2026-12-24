using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using DropInput = SLForge.Greenfield.Wire.ItemDropped;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemDropped(nint context, DropInput* input)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                DropInput value = *input;
                if (value.ConnectionId == -1 || value.Serial > ushort.MaxValue || value.Reason is < 0 or > 9)
                    return (int)NotificationStatus.InvalidInput;
                var player = new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
                owner.Notifications.ItemDropped(player, value.Serial, (ItemTypeId)value.ItemType, value.PickupNetId,
                    (ItemDropReason)value.Reason);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
