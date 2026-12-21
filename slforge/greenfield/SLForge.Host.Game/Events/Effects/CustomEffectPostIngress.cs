using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static readonly UTF8Encoding CustomEffectPostUtf8 = new(false, true);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int CustomEffectApplied(nint context, CustomEffectPostV1* input, byte* type) =>
        DecodeCustomEffectPost(context, input, type, false);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int CustomEffectRemoved(nint context, CustomEffectPostV1* input, byte* type) =>
        DecodeCustomEffectPost(context, input, type, true);

    private static int DecodeCustomEffectPost(nint context, CustomEffectPostV1* input, byte* type, bool removed)
    {
        if (input == null || type == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.CustomEffectPostEnabled) return (int)NotificationStatus.HostError;
                var row = *input;
                if (row.ConnectionId < 0 || row.InstanceGeneration == 0 || row.Reserved != 0 ||
                    row.TypeBytes is < 1 or > 128 || !float.IsFinite(row.Intensity) ||
                    !float.IsFinite(row.Remaining) || row.Remaining < 0 ||
                    (removed ? row.Cause is < 0 or > 5 || row.Intensity != 0 || row.Remaining != 0 : row.Cause != 0))
                    return (int)NotificationStatus.InvalidInput;
                string owned = CustomEffectPostUtf8.GetString(new ReadOnlySpan<byte>(type, (int)row.TypeBytes));
                if (removed) owner.Notifications.CustomEffectRemoved(row, owned);
                else owner.Notifications.CustomEffectApplied(row, owned);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (DecoderFallbackException) { return (int)NotificationStatus.InvalidInput; }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
