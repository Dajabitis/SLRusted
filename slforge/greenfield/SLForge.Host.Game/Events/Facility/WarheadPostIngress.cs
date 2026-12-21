using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadStarted(nint context, WarheadStartedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.WarheadPostEnabled, static (notifications, value) =>
        {
            if (value.Automatic is not (0 or 1)) return NotificationStatus.InvalidInput;
            notifications.WarheadStarted(value.Automatic != 0);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadDetonated(nint context)
    {
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.WarheadPostEnabled) return (int)NotificationStatus.HostError;
                owner.Notifications.WarheadDetonated();
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadCancelled(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, static owner => owner.WarheadPostEnabled, static (notifications, value) =>
        {
            if (value.Reserved != 0 || (value.ConnectionId < 0 &&
                (value.ConnectionId != -1 || value.NetId != 0 || value.PlayerId != 0 || value.Incarnation != 0))) return NotificationStatus.InvalidInput;
            notifications.WarheadCancelled(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadLeverToggled(nint context, WarheadLeverPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.WarheadPostEnabled, static (notifications, value) =>
        {
            if (value.Actor.ConnectionId < 0 || value.Actor.Reserved != 0 || value.Enabled is not (0 or 1)) return NotificationStatus.InvalidInput;
            notifications.WarheadLeverToggled(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WarheadPanelUnlocked(nint context, WarheadUnlockPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.WarheadPostEnabled, static (notifications, value) =>
        {
            if (value.Actor.ConnectionId < 0 || value.Actor.Reserved != 0 || value.ReservedTail != 0) return NotificationStatus.InvalidInput;
            notifications.WarheadPanelUnlocked(value);
            return NotificationStatus.Ok;
        });
}
