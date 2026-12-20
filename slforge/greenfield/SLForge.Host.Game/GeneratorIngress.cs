using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;
using GeneratorStartedInput = SLForge.Greenfield.Wire.GeneratorStarted;
using GeneratorEngagedInput = SLForge.Greenfield.Wire.GeneratorEngaged;
using GeneratorUnlockedInput = SLForge.Greenfield.Wire.GeneratorUnlocked;
using GeneratorDoorToggledInput = SLForge.Greenfield.Wire.GeneratorDoorToggled;
using GeneratorActivationStoppedInput = SLForge.Greenfield.Wire.GeneratorActivationStopped;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorStarted(nint context, GeneratorStartedInput* input) =>
        ScopedNotification(context, input, static owner => owner.GeneratorCohortEnabled, static (notifications, value) =>
        {
            if (!TryGeneratorActor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, out var player))
                return NotificationStatus.InvalidInput;
            notifications.GeneratorStarted(player, value.GeneratorNetId);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorEngaged(nint context, GeneratorEngagedInput* input) =>
        ScopedNotification(context, input, static owner => owner.GeneratorCohortEnabled, static (notifications, value) =>
        {
            PlayerIncarnationIdentity? player = null;
            if (value.ConnectionId != -1 || value.NetId != 0 || value.PlayerId != 0 || value.Incarnation != 0)
            {
                if (!TryGeneratorActor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, out var actor))
                    return NotificationStatus.InvalidInput;
                player = actor;
            }
            notifications.GeneratorEngaged(player, value.GeneratorNetId);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorUnlocked(nint context, GeneratorUnlockedInput* input) =>
        ScopedNotification(context, input, static owner => owner.GeneratorCohortEnabled, static (notifications, value) =>
        {
            if (!TryGeneratorActor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, out var player))
                return NotificationStatus.InvalidInput;
            notifications.GeneratorUnlocked(player, value.GeneratorNetId);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorDoorToggled(nint context, GeneratorDoorToggledInput* input) =>
        ScopedNotification(context, input, static owner => owner.GeneratorCohortEnabled, static (notifications, value) =>
        {
            if (!TryGeneratorActor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, out var player))
                return NotificationStatus.InvalidInput;
            if (value.Opened is < 0 or > 1) return NotificationStatus.InvalidInput;
            notifications.GeneratorDoorToggled(player, value.GeneratorNetId, value.Opened != 0);
            return NotificationStatus.Ok;
        });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int GeneratorActivationStopped(nint context, GeneratorActivationStoppedInput* input) =>
        ScopedNotification(context, input, static owner => owner.GeneratorCohortEnabled, static (notifications, value) =>
        {
            if (!TryGeneratorActor(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation, out var player))
                return NotificationStatus.InvalidInput;
            if (value.ViaCancelButton is < 0 or > 1) return NotificationStatus.InvalidInput;
            notifications.GeneratorActivationStopped(player, value.GeneratorNetId, value.ViaCancelButton != 0);
            return NotificationStatus.Ok;
        });

    private static int ScopedNotification<T>(nint context, T* input, Predicate<ManagedEventOwner> enabled,
        Func<GameNotifications, T, NotificationStatus> publish) where T : unmanaged
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!enabled(owner)) return (int)NotificationStatus.HostError;
                return (int)publish(owner.Notifications, *input);
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }

    private static bool TryGeneratorActor(int connection, uint net, int player, ulong incarnation,
        out PlayerIncarnationIdentity identity)
    {
        identity = default;
        if (connection < 0 || net == 0 || incarnation == 0) return false;
        identity = new(connection, net, player, incarnation);
        return true;
    }
}
