using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static readonly UTF8Encoding StockEffectStateUtf8 = new(false, true);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int EffectStateChanged(nint context, StockEffectStateV1* input, byte* name)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.StockEffectStateEnabled) return (int)NotificationStatus.HostError;
                var row = *input;
                if (row.Reserved != 0 || row.Actor.Reserved != 0 ||
                    row.Intensity is < 0 or > 255 || row.Enabled is < 0 or > 1 ||
                    row.NameBytes is < 0 or > 4096 || (row.NameBytes > 0 && name == null))
                    return (int)NotificationStatus.InvalidInput;
                var owned = row.NameBytes == 0 ? string.Empty
                    : StockEffectStateUtf8.GetString(new ReadOnlySpan<byte>(name, row.NameBytes));
                owner.Notifications.EffectStateChanged(row, owned);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
