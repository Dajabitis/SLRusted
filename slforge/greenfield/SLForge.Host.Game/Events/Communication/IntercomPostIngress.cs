using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int IntercomUsageStarted(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.IntercomPost, static (notifications, value) =>
        {
            if (value.ConnectionId == -1 || value.Reserved != 0) return NotificationStatus.InvalidInput;
            notifications.IntercomUsageStarted(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int IntercomUsageEnded(nint context) =>
        ScopedNotification(context, GameRouteOptions.IntercomPost,
            static notifications => notifications.IntercomUsageEnded());
}
