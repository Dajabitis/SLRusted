using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static bool ValidArrival(PlayerIdentityV1 input) =>
        input.ConnectionId != -1 && input.NetId != 0 && input.Incarnation != 0 && input.Reserved == 0;

    private static PlayerEvent Arrival(PlayerIdentityV1 input) =>
        new(input.ConnectionId, input.NetId, input.PlayerId, input.Incarnation);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerAdded(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.Arrival, static (notifications, value) =>
        {
            if (!ValidArrival(value)) return NotificationStatus.InvalidInput;
            notifications.PlayerAdded(Arrival(value));
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerJoined(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.Arrival, static (notifications, value) =>
        {
            if (!ValidArrival(value)) return NotificationStatus.InvalidInput;
            notifications.PlayerJoined(Arrival(value));
            return NotificationStatus.Ok;
        });
}
