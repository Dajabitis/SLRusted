using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using HealedInput = SLForge.Greenfield.Wire.PlayerHealed;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerHealed(nint token, HealedInput* input)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (owner.Notifications.Interest is null) return (int)NotificationStatus.HostError;
                HealedInput value = *input;
                if (value.ConnectionId < 0 || !float.IsFinite(value.Amount) || value.Amount < 0 ||
                    !float.IsFinite(value.HealthAfter) || value.HealthAfter < 0)
                    return (int)NotificationStatus.InvalidInput;
                owner.Notifications.PlayerHealed(value.ConnectionId, value.NetId, value.PlayerId, value.Incarnation,
                    value.Amount, value.HealthAfter);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }

    // Shared cold endpoint for the process's existing owner poll/drain; not part of event dispatch.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int FlushEventInterest(nint token)
    {
        try
        {
            GameOwnerStatus admission = ManagedEventOwner.Lookup(token, out var owner);
            if (admission != GameOwnerStatus.Ok) return (int)admission;
            owner!.Notifications.Interest?.Flush();
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception) { return (int)GameOwnerStatus.InternalError; }
    }
}
