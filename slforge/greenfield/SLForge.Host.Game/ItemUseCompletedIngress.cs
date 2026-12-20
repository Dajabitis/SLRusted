using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static readonly UTF8Encoding CompletedUtf8 = new(false, true);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ItemUseCompleted(nint context, ItemUseCompletedV1* input, byte* type, byte* state)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.ItemUseCompletedEnabled) return (int)NotificationStatus.HostError;
                var row = *input;
                if (row.ConnectionId < 0 || row.Serial > ushort.MaxValue || row.Reserved != 0)
                    return (int)NotificationStatus.InvalidInput;
                if (row.InstanceGeneration == 0 || row.TypeGeneration == 0)
                {
                    if (row.InstanceGeneration != 0 || row.TypeGeneration != 0 ||
                        row.TypeBytes != 0 || row.StateBytes != 0 || type != null || state != null)
                        return (int)NotificationStatus.InvalidInput;
                    owner.Notifications.ItemUseCompleted(row, null, null);
                }
                else
                {
                    if (type == null || row.TypeBytes is < 1 or > 128 ||
                        row.StateBytes > 16384 || (row.StateBytes > 0 && state == null))
                        return (int)NotificationStatus.InvalidInput;
                    // Trusted native readable spans exist only for this call. Materialize
                    // owned strings before delivery; an empty custom state is not null.
                    string id = CompletedUtf8.GetString(new ReadOnlySpan<byte>(type, (int)row.TypeBytes));
                    string snapshot = row.StateBytes == 0 ? string.Empty
                        : CompletedUtf8.GetString(new ReadOnlySpan<byte>(state, (int)row.StateBytes));
                    owner.Notifications.ItemUseCompleted(row, id, snapshot);
                }
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (DecoderFallbackException) { return (int)NotificationStatus.InvalidInput; }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
