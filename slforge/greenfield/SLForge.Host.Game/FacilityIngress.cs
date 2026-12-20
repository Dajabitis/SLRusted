using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;
using DoorInteractedInput = SLForge.Greenfield.Wire.DoorInteracted;
using ElevatorUsedInput = SLForge.Greenfield.Wire.ElevatorUsed;
using LockerToggledInput = SLForge.Greenfield.Wire.LockerToggled;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int DoorInteracted(nint context, DoorInteractedInput* input) =>
        ScopedNotification(context, input, static owner => owner.FacilityCohortEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || value.Opened is < 0 or > 1) return NotificationStatus.InvalidInput;
            var actor = new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
            notifications.DoorInteracted(actor, value.DoorNetId, value.ColliderId, value.Opened != 0);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ElevatorUsed(nint context, ElevatorUsedInput* input) =>
        ScopedNotification(context, input, static owner => owner.FacilityCohortEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0) return NotificationStatus.InvalidInput;
            var actor = new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
            notifications.ElevatorUsed(actor, value.ElevatorNetId, value.ColliderId);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int LockerToggled(nint context, LockerToggledInput* input) =>
        ScopedNotification(context, input, static owner => owner.FacilityCohortEnabled, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || value.Opened is < 0 or > 1) return NotificationStatus.InvalidInput;
            var actor = new PlayerIncarnationIdentity(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation);
            notifications.LockerToggled(actor, value.LockerNetId, value.Chamber, value.ColliderId, value.Opened != 0);
            return NotificationStatus.Ok;
        });

}
