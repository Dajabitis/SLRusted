using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static bool ValidItemLifecycle(ItemUsePostV1 value) =>
        value.ConnectionId >= 0 && value.Serial <= ushort.MaxValue && value.Reserved == 0;

    private static bool ValidItemLifecycle(ReloadPostV1 value) =>
        value.ConnectionId >= 0 && value.Serial <= ushort.MaxValue && value.Reserved == 0 &&
        value.ReservedTail == 0 && value.Unloading is 0 or 1;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemUseStarted(nint context, ItemUsePostV1* input) =>
        ScopedNotification(context, input, static owner => owner.ItemLifecyclePostEnabled, static (notifications, value) =>
        {
            if (!ValidItemLifecycle(value)) return NotificationStatus.InvalidInput;
            notifications.ItemUseStarted(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemUseActivated(nint context, ItemUsePostV1* input) =>
        ScopedNotification(context, input, static owner => owner.ItemLifecyclePostEnabled, static (notifications, value) =>
        {
            if (!ValidItemLifecycle(value)) return NotificationStatus.InvalidInput;
            notifications.ItemUseActivated(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemUseCancelled(nint context, ItemUsePostV1* input) =>
        ScopedNotification(context, input, static owner => owner.ItemLifecyclePostEnabled, static (notifications, value) =>
        {
            if (!ValidItemLifecycle(value)) return NotificationStatus.InvalidInput;
            notifications.ItemUseCancelled(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ReloadStarted(nint context, ReloadPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.ItemLifecyclePostEnabled, static (notifications, value) =>
        {
            if (!ValidItemLifecycle(value)) return NotificationStatus.InvalidInput;
            notifications.ReloadStarted(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ReloadCompleted(nint context, ReloadPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.ItemLifecyclePostEnabled, static (notifications, value) =>
        {
            if (!ValidItemLifecycle(value)) return NotificationStatus.InvalidInput;
            notifications.ReloadCompleted(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ReloadCancelled(nint context, ReloadPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.ItemLifecyclePostEnabled, static (notifications, value) =>
        {
            if (!ValidItemLifecycle(value)) return NotificationStatus.InvalidInput;
            notifications.ReloadCancelled(value);
            return NotificationStatus.Ok;
        });

}
