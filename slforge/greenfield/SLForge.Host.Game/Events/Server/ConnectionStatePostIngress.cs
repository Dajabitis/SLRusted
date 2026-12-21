using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ConnectionOpened(nint context, ConnectionStateV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.ConnectionStatePost, static (notifications, row) =>
        {
            if (!ValidConnectionState(row)) return NotificationStatus.InvalidInput;
            notifications.ConnectionOpened(row);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ConnectionClosed(nint context, ConnectionStateV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.ConnectionStatePost, static (notifications, row) =>
        {
            if (!ValidConnectionState(row)) return NotificationStatus.InvalidInput;
            notifications.ConnectionClosed(row);
            return NotificationStatus.Ok;
        });

    private static bool ValidConnectionState(ConnectionStateV1 row) =>
        row.ConnectionId >= 0 && row.Reserved == 0;
}
