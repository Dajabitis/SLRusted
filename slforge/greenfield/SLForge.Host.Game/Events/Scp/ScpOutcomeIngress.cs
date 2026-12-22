using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int Scp049ResurrectionCompleted(nint context, Scp049ResurrectionPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.Scp049ResurrectionPost,
            static (notifications, value) =>
            {
                if (!Scp049ResurrectionPostPayload.TryDecode(value.Doctor, value.Revived, out var payload))
                    return NotificationStatus.InvalidInput;
                notifications.Scp049ResurrectionCompleted(payload);
                return NotificationStatus.Ok;
            });

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int Scp914ItemOutcome(nint context, Scp914ItemOutcomePostV1* input, Scp914ItemOutcomeRowV1* rows)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.IsRouteEnabled(GameRouteOptions.Scp914ItemOutcome)) return (int)NotificationStatus.HostError;
                var source = *input;
                if (source.RowSize != sizeof(Scp914ItemOutcomeRowV1) || (source.Count == 0) != (rows == null))
                    return (int)NotificationStatus.InvalidInput;
                var raw = new Scp914ItemOutcomePayloads.RawHeader(source.Scene, source.Count,
                    source.SourceItemType, source.SourceNetId, source.SourceSerial, source.SourceKind,
                    source.SourceWasHeld, source.Setting, source.Reserved0, source.Reserved1, source.Reserved2);
                if (!Scp914ItemOutcomePayloads.TryHeader(raw, out var header))
                    return (int)NotificationStatus.InvalidInput;

                // Trusted native owns these bounded, contiguous rows through this call.
                // Merely constructing the span does not read rows if the roster is idle.
                var values = header.Count == 0 ? ReadOnlySpan<Scp914ItemOutcomeRowV1>.Empty
                    : new ReadOnlySpan<Scp914ItemOutcomeRowV1>(rows, header.Count);
                return (int)owner.Notifications.Scp914ItemOutcome(header, values);
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
