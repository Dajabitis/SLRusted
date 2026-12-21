using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int IntercomUsageStarted(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, static owner => owner.IntercomPostEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || value.Reserved != 0) return NotificationStatus.InvalidInput;
            notifications.IntercomUsageStarted(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int IntercomUsageEnded(nint context) =>
        ScopedNotification(context, static owner => owner.IntercomPostEnabled,
            static notifications => notifications.IntercomUsageEnded());
}
