using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using HealedInput = SLForge.Greenfield.Wire.PlayerHealed;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerHealed(nint token, HealedInput* input) =>
        ScopedNotification(token, input, static owner => owner.EventInterest is not null, static (notifications, value) =>
        {
            if (value.ConnectionId < 0 || !float.IsFinite(value.Amount) || value.Amount < 0 ||
                !float.IsFinite(value.HealthAfter) || value.HealthAfter < 0)
                return NotificationStatus.InvalidInput;
            notifications.PlayerHealed(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                value.Amount, value.HealthAfter);
            return NotificationStatus.Ok;
        });

    // Shared cold endpoint for the process's existing owner poll/drain; not part of event dispatch.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int FlushEventInterest(nint token)
    {
        try
        {
            GameOwnerStatus admission = ManagedEventOwner.Lookup(token, out var owner);
            if (admission != GameOwnerStatus.Ok) return (int)admission;
            owner!.EventInterest?.Flush();
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception) { return (int)GameOwnerStatus.InternalError; }
    }
}
