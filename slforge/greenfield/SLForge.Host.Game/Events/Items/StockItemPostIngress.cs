using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int JailbirdAttacked(nint context, JailbirdAttackedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.StockItemPostEnabled, static (notifications, value) =>
        {
            if (!ItemPostPayloads.TryJailbirdAttacked(value.Actor, value.Serial, value.Charged, value.HitPlayer,
                    value.Damage, out var payload))
                return NotificationStatus.InvalidInput;
            notifications.JailbirdAttacked(payload);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int JailbirdExploded(nint context, JailbirdExplodedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.StockItemPostEnabled, static (notifications, value) =>
        {
            if (value.ReservedTail != 0 || !ItemPostPayloads.TryJailbirdExploded(value.Actor, value.Serial, out var payload))
                return NotificationStatus.InvalidInput;
            notifications.JailbirdExploded(payload);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int MicroHidExploded(nint context, MicroHidExplodedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.StockItemPostEnabled, static (notifications, value) =>
        {
            if (value.ReservedTail != 0 || !ItemPostPayloads.TryMicroHidExploded(value.Actor, value.Serial, out var payload))
                return NotificationStatus.InvalidInput;
            notifications.MicroHidExploded(payload);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int MicroHidWindDown(nint context, MicroHidWindDownPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.StockItemPostEnabled, static (notifications, value) =>
        {
            if (!ItemPostPayloads.TryMicroHidWindDown(value.Actor, value.Serial, value.Readiness, out var payload))
                return NotificationStatus.InvalidInput;
            notifications.MicroHidWindDown(payload);
            return NotificationStatus.Ok;
        });
}
