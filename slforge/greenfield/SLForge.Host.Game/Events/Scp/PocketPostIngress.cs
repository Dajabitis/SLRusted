using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static bool ValidPocketVictim(PlayerIdentityV1 value) =>
        value.ConnectionId >= 0 && value.Reserved == 0;

    private static bool ValidPocketCapture(PocketCapturePostV1 value) =>
        ValidPocketVictim(value.Victim) && value.Attacker.Reserved == 0 &&
        (value.Attacker.ConnectionId >= 0 || (value.Attacker.ConnectionId == -1 &&
            value.Attacker.NetId == 0 && value.Attacker.PlayerId == 0 && value.Attacker.Incarnation == 0));

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PocketDimensionCaptured(nint context, PocketCapturePostV1* input) =>
        ScopedNotification(context, input, static owner => owner.PocketPostEnabled, static (notifications, value) =>
        {
            if (!ValidPocketCapture(value)) return NotificationStatus.InvalidInput;
            notifications.PocketDimensionCaptured(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PocketDimensionEscaped(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, static owner => owner.PocketPostEnabled, static (notifications, value) =>
        {
            if (!ValidPocketVictim(value)) return NotificationStatus.InvalidInput;
            notifications.PocketDimensionEscaped(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PocketDimensionFailed(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, static owner => owner.PocketPostEnabled, static (notifications, value) =>
        {
            if (!ValidPocketVictim(value)) return NotificationStatus.InvalidInput;
            notifications.PocketDimensionFailed(value);
            return NotificationStatus.Ok;
        });

}
