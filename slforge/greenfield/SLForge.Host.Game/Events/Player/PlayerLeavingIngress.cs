using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerLeaving(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.PlayerLeaving, static (notifications, value) =>
        {
            if (value.ConnectionId == -1 || value.Reserved != 0) return NotificationStatus.InvalidInput;
            notifications.PlayerLeaving(value);
            return NotificationStatus.Ok;
        });
}
