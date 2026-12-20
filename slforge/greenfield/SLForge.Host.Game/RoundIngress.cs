using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;
using RoundStartedInput = SLForge.Greenfield.Wire.RoundStarted;
using RoundEndedInput = SLForge.Greenfield.Wire.RoundEnded;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoundStarted(nint context, RoundStartedInput* input) =>
        ScopedNotification(context, input, static owner => owner.RoundCohortEnabled, static (notifications, value) =>
        {
            if (value.PlayersSpawned < 0) return NotificationStatus.InvalidInput;
            notifications.RoundStarted(value.PlayersSpawned);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoundEnded(nint context, RoundEndedInput* input) =>
        ScopedNotification(context, input, static owner => owner.RoundCohortEnabled, static (notifications, value) =>
        {
            if (value.Winner is < 0 or > 4) return NotificationStatus.InvalidInput;
            notifications.RoundEnded((RoundWinner)value.Winner);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoundRestarted(nint context)
    {
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.RoundCohortEnabled) return (int)NotificationStatus.HostError;
                owner.Notifications.RoundRestarted();
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
