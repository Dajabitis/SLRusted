using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static bool ValidFirearmActor(PlayerIdentityV1 actor) =>
        actor.ConnectionId != -1 && actor.Reserved == 0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ShotFired(nint context, ShotFiredPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.FirearmFirePost, static (notifications, value) =>
        {
            if (!ValidFirearmActor(value.Actor) || value.Serial > ushort.MaxValue || value.Bullets is < 0 or > 64)
                return NotificationStatus.InvalidInput;
            notifications.ShotFired(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int DryFired(nint context, DryFiredPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.FirearmFirePost, static (notifications, value) =>
        {
            if (!ValidFirearmActor(value.Actor) || value.Serial > ushort.MaxValue || value.ReservedTail != 0)
                return NotificationStatus.InvalidInput;
            notifications.DryFired(value);
            return NotificationStatus.Ok;
        });
}
