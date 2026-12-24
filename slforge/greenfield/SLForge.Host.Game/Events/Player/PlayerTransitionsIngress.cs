using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerEscaped(nint context, PlayerEscapedPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.PlayerTransitions, static (notifications, value) =>
        {
            if (value.Actor.ConnectionId == -1 || value.Actor.Reserved != 0 ||
                value.Scenario is < 1 or > 4 || value.NewRole is < -128 or > 127)
                return NotificationStatus.InvalidInput;
            notifications.PlayerEscaped(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerTeleported(nint context, PlayerTeleportedPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.PlayerTransitions, static (notifications, value) =>
        {
            if (value.Actor.ConnectionId == -1 || value.Actor.Reserved != 0 ||
                !float.IsFinite(value.FromX) || !float.IsFinite(value.FromY) || !float.IsFinite(value.FromZ) ||
                !float.IsFinite(value.ToX) || !float.IsFinite(value.ToY) || !float.IsFinite(value.ToZ))
                return NotificationStatus.InvalidInput;
            notifications.PlayerTeleported(value);
            return NotificationStatus.Ok;
        });
}
