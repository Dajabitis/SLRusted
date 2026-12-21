using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerLeaving(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, static owner => owner.PlayerLeavingEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || value.Reserved != 0) return NotificationStatus.InvalidInput;
            notifications.PlayerLeaving(value);
            return NotificationStatus.Ok;
        });
}
