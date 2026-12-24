using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerHandcuffed(nint context, HandcuffedPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.HandcuffPost, static (notifications, value) =>
        {
            if (value.Victim.ConnectionId == -1 || value.Victim.Reserved != 0 || value.Attacker.Reserved != 0 || (value.Attacker.ConnectionId == -1 &&
                (value.Attacker.ConnectionId != -1 || value.Attacker.NetId != 0 || value.Attacker.PlayerId != 0 || value.Attacker.Incarnation != 0)))
                return NotificationStatus.InvalidInput;
            notifications.PlayerHandcuffed(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerHandcuffsRemoved(nint context, HandcuffsRemovedPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.HandcuffPost, static (notifications, value) =>
        {
            if (value.Victim.ConnectionId == -1 || value.Victim.Reserved != 0 || value.ReservedTail != 0)
                return NotificationStatus.InvalidInput;
            notifications.PlayerHandcuffsRemoved(value);
            return NotificationStatus.Ok;
        });
}
