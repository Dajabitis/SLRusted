using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using Scp914ActivatedInput = SLForge.Greenfield.Wire.Scp914Activated;
using Scp914KnobChangedInput = SLForge.Greenfield.Wire.Scp914KnobChanged;
using Scp914CycleCompletedInput = SLForge.Greenfield.Wire.Scp914CycleCompleted;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    // Match the native/Named sentinel exactly. A present actor may still be unresolved.
    private static bool ValidScp914Actor(int connection, uint net, int player, ulong incarnation, bool nullable) =>
        connection >= 0 || (nullable && connection == -1 && net == 0 && player == 0 && incarnation == 0);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int Scp914Activated(nint context, Scp914ActivatedInput* input) =>
        ScopedNotification(context, input, static owner => owner.Scp914PostEnabled, static (notifications, value) =>
        {
            if (value.Reserved != 0 ||
                !ValidScp914Actor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, nullable: false) ||
                value.Setting is < 0 or > 4) return NotificationStatus.InvalidInput;
            notifications.Scp914Activated(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int Scp914KnobChanged(nint context, Scp914KnobChangedInput* input) =>
        ScopedNotification(context, input, static owner => owner.Scp914PostEnabled, static (notifications, value) =>
        {
            if (value.Reserved != 0 ||
                !ValidScp914Actor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, nullable: false) ||
                value.Previous is < 0 or > 4 || value.Current is < 0 or > 4) return NotificationStatus.InvalidInput;
            notifications.Scp914KnobChanged(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int Scp914CycleCompleted(nint context, Scp914CycleCompletedInput* input) =>
        ScopedNotification(context, input, static owner => owner.Scp914PostEnabled, static (notifications, value) =>
        {
            if (value.Reserved != 0 ||
                !ValidScp914Actor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, nullable: true) ||
                value.Setting is < 0 or > 4 || value.Mode is < 0 or > 7) return NotificationStatus.InvalidInput;
            notifications.Scp914CycleCompleted(value);
            return NotificationStatus.Ok;
        });

}
