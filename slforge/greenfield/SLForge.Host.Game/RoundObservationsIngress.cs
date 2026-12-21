using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WaveSpawned(nint context, WaveSpawnedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.RoundObservationsEnabled, static (notifications, value) =>
        {
            if (value.Wave is < 0 or > 3 || value.Spawned < 0)
                return NotificationStatus.InvalidInput;
            notifications.WaveSpawned(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoundRestartRequested(nint context, RoundRestartRequestedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.RoundObservationsEnabled, static (notifications, value) =>
        {
            if (value.Automatic is < 0 or > 1 || value.Reserved != 0)
                return NotificationStatus.InvalidInput;
            notifications.RoundRestartRequested(value);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int WaitingForPlayersEntered(nint context, WaitingForPlayersEnteredV1* input) =>
        ScopedNotification(context, input, static owner => owner.RoundObservationsEnabled, static (notifications, value) =>
        {
            if (value.SceneId == 0)
                return NotificationStatus.InvalidInput;
            notifications.WaitingForPlayersEntered(value);
            return NotificationStatus.Ok;
        });
}
