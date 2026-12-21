using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int CassieAnnouncementQueued(nint context, CassieAnnouncementQueuedPostV1* input, byte* content)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.IsRouteEnabled(GameRouteOptions.CassieRadioPost)) return (int)NotificationStatus.HostError;
                var row = *input;
                if (row.ContentBytes > CassieRadioPayloads.CassieMaxUtf8Bytes ||
                    (row.ContentBytes != 0 && content == null))
                    return (int)NotificationStatus.InvalidInput;

                // Native owns exactly these bytes for this call. Decode into an owned string;
                // neither the span nor the native address is retained or passed to plugins.
                var bytes = row.ContentBytes == 0 ? ReadOnlySpan<byte>.Empty
                    : new ReadOnlySpan<byte>(content, (int)row.ContentBytes);
                if (!CassieRadioPayloads.TryCassie(bytes, row.Background, row.SubtitlesMode, row.Priority,
                        out var payload))
                    return (int)NotificationStatus.InvalidInput;
                owner.Notifications.CassieAnnouncementQueued(payload);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RadioToggled(nint context, RadioToggledPostV1* input) =>
        ScopedNotification(context, input, GameRouteOptions.CassieRadioPost, static (notifications, value) =>
        {
            if (value.Actor.Reserved != 0 || value.ReservedTail != 0 ||
                !CassieRadioPayloads.TryRadio(value.Actor.ConnectionId, value.Actor.NetId, value.Actor.PlayerId,
                    value.Actor.Incarnation, value.Serial, value.Enabled, value.Range, out var payload))
                return NotificationStatus.InvalidInput;
            notifications.RadioToggled(payload);
            return NotificationStatus.Ok;
        });
}
