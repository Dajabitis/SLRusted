using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemSelected(nint context, ItemSelectedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.InventoryStatePostEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || value.Serial > ushort.MaxValue || value.Reserved != 0 || !(value.PreviousSerial <= ushort.MaxValue)) return NotificationStatus.InvalidInput;
            notifications.ItemSelected(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemRemoved(nint context, ItemRemovedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.InventoryStatePostEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || value.Serial > ushort.MaxValue || value.Reserved != 0 || !(value.Cause is >= 0 and <= 4 && value.ReservedTail == 0)) return NotificationStatus.InvalidInput;
            notifications.ItemRemoved(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int AttachmentChanged(nint context, AttachmentChangedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.InventoryStatePostEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || value.Serial > ushort.MaxValue || value.Reserved != 0) return NotificationStatus.InvalidInput;
            notifications.AttachmentChanged(value);
            return NotificationStatus.Ok;
        });
}
