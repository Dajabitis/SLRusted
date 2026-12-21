using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static int ScopedNotification<T>(nint context, T* input, GameRouteOptions requiredRoute,
        Func<GameNotifications, T, NotificationStatus> publish) where T : unmanaged
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.IsRouteEnabled(requiredRoute)) return (int)NotificationStatus.HostError;
                return (int)publish(owner.Notifications, *input);
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }

    private static int ScopedNotification(nint context, GameRouteOptions requiredRoute,
        Action<GameNotifications> publish)
    {
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.IsRouteEnabled(requiredRoute)) return (int)NotificationStatus.HostError;
                publish(owner.Notifications);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
