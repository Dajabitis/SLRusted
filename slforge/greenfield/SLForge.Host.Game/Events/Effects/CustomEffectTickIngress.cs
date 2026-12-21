using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int CustomEffectTicked(nint token, CustomEffectPostV1* input, byte* type)
    {
        if (input == null || type == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.IsRouteEnabled(GameRouteOptions.CustomEffectTick)) return (int)NotificationStatus.HostError;
                var row = *input;
                if (!CustomEffectTickPayload.ValidHeader(in row))
                    return (int)NotificationStatus.InvalidInput;
                return (int)owner.Notifications.CustomEffectTicked(in row,
                    new ReadOnlySpan<byte>(type, (int)row.TypeBytes));
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
