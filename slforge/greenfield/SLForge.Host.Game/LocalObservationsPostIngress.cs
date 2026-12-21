using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int LandlineUsed(nint context, LandlineUsedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.LocalObservationsPostEnabled, static (notifications, value) =>
        {
            if (!LocalObservationPayloads.TryLandline(value.Actor, value.PhoneNetId, value.State, out var payload))
                return NotificationStatus.InvalidInput;
            notifications.LandlineUsed(payload);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int SpectatingTargetChanged(nint context, SpectatingTargetChangedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.LocalObservationsPostEnabled, static (notifications, value) =>
        {
            var previous = new LocalObservationPayloads.TargetFields(value.PreviousTargetNetId,
                value.PreviousTargetConnectionId, value.PreviousTargetPlayerId, value.PreviousTargetIncarnation);
            var current = new LocalObservationPayloads.TargetFields(value.NewTargetNetId,
                value.NewTargetConnectionId, value.NewTargetPlayerId, value.NewTargetIncarnation);
            if (!LocalObservationPayloads.TrySpectating(value.Observer, previous, current, out var payload))
                return NotificationStatus.InvalidInput;
            notifications.SpectatingTargetChanged(payload);
            return NotificationStatus.Ok;
        });
}
