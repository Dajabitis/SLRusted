using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadStarted(nint context, WarheadStartedPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.WarheadPost, static (notifications, value) =>
        {
            if (value.Automatic is not (0 or 1)) return NotificationStatus.InvalidInput;
            notifications.WarheadStarted(value.Automatic != 0);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadDetonated(nint context) =>
        ScopedNotification(context, GameRouteOptions.WarheadPost,
            static notifications => notifications.WarheadDetonated());

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadCancelled(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.WarheadPost, static (notifications, value) =>
        {
            if (value.Reserved != 0 || (value.ConnectionId == -1 &&
                (value.ConnectionId != -1 || value.NetId != 0 || value.PlayerId != 0 || value.Incarnation != 0))) return NotificationStatus.InvalidInput;
            notifications.WarheadCancelled(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadLeverToggled(nint context, WarheadLeverPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.WarheadPost, static (notifications, value) =>
        {
            if (value.Actor.ConnectionId == -1 || value.Actor.Reserved != 0 || value.Enabled is not (0 or 1)) return NotificationStatus.InvalidInput;
            notifications.WarheadLeverToggled(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadPanelUnlocked(nint context, WarheadUnlockPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.WarheadPost, static (notifications, value) =>
        {
            if (value.Actor.ConnectionId == -1 || value.Actor.Reserved != 0 || value.ReservedTail != 0) return NotificationStatus.InvalidInput;
            notifications.WarheadPanelUnlocked(value);
            return NotificationStatus.Ok;
        });
}
