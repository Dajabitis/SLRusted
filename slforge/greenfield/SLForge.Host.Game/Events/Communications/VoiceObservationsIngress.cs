using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static bool ValidVoiceActor(PlayerIdentityV1 actor) =>
        actor.ConnectionId >= 0 && actor.Reserved == 0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int VoiceChannelChanged(nint context, VoiceChannelChangedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.VoiceObservationsEnabled, static (notifications, value) =>
        {
            if (!ValidVoiceActor(value.Actor) || value.Channel is < 1 or > 10 || value.ReservedTail != 0)
                return NotificationStatus.InvalidInput;
            notifications.VoiceChannelChanged(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int MuteFlagsChanged(nint context, MuteFlagsChangedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.VoiceObservationsEnabled, static (notifications, value) =>
        {
            if (!ValidVoiceActor(value.Actor) || value.Flags is < 0 or > 15 || value.ReservedTail != 0)
                return NotificationStatus.InvalidInput;
            notifications.MuteFlagsChanged(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int VoiceStartedTransmitting(nint context, PlayerIdentityV1* input) =>
        ScopedNotification(context, input, static owner => owner.VoiceObservationsEnabled, static (notifications, value) =>
        {
            if (!ValidVoiceActor(value)) return NotificationStatus.InvalidInput;
            notifications.VoiceStartedTransmitting(value);
            return NotificationStatus.Ok;
        });
}
