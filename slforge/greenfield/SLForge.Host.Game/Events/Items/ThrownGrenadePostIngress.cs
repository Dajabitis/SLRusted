using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Features.Items;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ThrowableThrown(nint context, ThrowableThrownPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.ThrownGrenadePost, static (notifications, value) =>
        {
            if (value.Actor.ConnectionId < 0 || value.Actor.Reserved != 0 || value.ReservedTail != 0 ||
                value.Serial > ushort.MaxValue || !Enum.IsDefined((ItemTypeId)value.ItemType) ||
                value.Full is < 0 or > 1 || value.Cooked is < 0 or > 1)
                return NotificationStatus.InvalidInput;
            notifications.ThrowableThrown(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GrenadeExploded(nint context, GrenadeExplodedPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.ThrownGrenadePost, static (notifications, value) =>
        {
            var attacker = value.Attacker;
            if (attacker.ConnectionId < -1 || attacker.Reserved != 0 || value.ReservedTail != 0 ||
                (attacker.ConnectionId == -1 && (attacker.NetId != 0 || attacker.PlayerId != 0 || attacker.Incarnation != 0)) ||
                !float.IsFinite(value.PositionX) || !float.IsFinite(value.PositionY) || !float.IsFinite(value.PositionZ))
                return NotificationStatus.InvalidInput;
            notifications.GrenadeExploded(value);
            return NotificationStatus.Ok;
        });
}
