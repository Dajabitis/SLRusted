using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static bool ValidObservationIdentity(PlayerIdentityV1 actor) =>
        actor.ConnectionId >= 0 && actor.Reserved == 0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int AbilityUsed(nint context, SessionAbilityUsedV1* input) =>
        ScopedNotification(context, input, static owner => owner.SessionObservationsEnabled, static (notifications, value) =>
        {
            if (!ValidObservationIdentity(value.Actor) || value.Role is < -128 or > 127 || value.AbilityIndex < 0)
                return NotificationStatus.InvalidInput;
            notifications.AbilityUsed(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int TeslaShocked(nint context, SessionTeslaShockedV1* input) =>
        ScopedNotification(context, input, static owner => owner.SessionObservationsEnabled, static (notifications, value) =>
        {
            if (!ValidObservationIdentity(value.Actor) || value.Reserved != 0) return NotificationStatus.InvalidInput;
            notifications.TeslaShocked(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int DecontaminationPhaseChanged(nint context, SessionDecontaminationPhaseV1* input) =>
        ScopedNotification(context, input, static owner => owner.SessionObservationsEnabled, static (notifications, value) =>
        {
            if (value.PhaseIndex < 0 || !float.IsFinite(value.Elapsed) || value.Elapsed < 0)
                return NotificationStatus.InvalidInput;
            notifications.DecontaminationPhaseChanged(value);
            return NotificationStatus.Ok;
        });
}
