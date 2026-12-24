using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    // Native post-commit ingress. The report is read-only and arrives only after the
    // real native health write (including fatal commits); nothing here can apply,
    // roll back or schedule damage. A failure in managed dispatch is isolated from
    // the committed native state and from the rest of the tick.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int AfterDamage(nint token, AfterDamagePostV1* input)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return (int)NotificationStatus.HostError;
            bool accepted;
            try
            {
                if (!owner.IsRouteEnabled(GameRouteOptions.AfterDamage))
                    return (int)NotificationStatus.HostError;
                AfterDamagePostV1 value = *input;
                if (value.DamageId == 0 || value.Victim == -1 || value.HasAttacker is not (0 or 1) ||
                    (value.HasAttacker != 0 && value.Attacker == -1) ||
                    value.KindTag is < 0 or > 255 || value.Translation is < 0 or > 255 ||
                    value.Killed is not (0 or 1) ||
                    !double.IsFinite(value.OriginalAmount) || !double.IsFinite(value.AppliedAmount) ||
                    value.AppliedAmount < 0.0)
                    return (int)NotificationStatus.InvalidInput;
                accepted = owner.Notifications.AfterDamage(in value);
            }
            finally { owner.Exit(); }
            // The native commit is final; a refused/stale managed post must not be
            // retried or treated as a failed damage. Only a missing route/dispatcher
            // (a host configuration fault) is reported back for diagnosis.
            return accepted ? (int)NotificationStatus.Ok : (int)NotificationStatus.HostError;
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
