using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ConnectionOpened(nint context, ConnectionStateV1* input) =>
        DecodeConnectionState(context, input, opened: true);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int ConnectionClosed(nint context, ConnectionStateV1* input) =>
        DecodeConnectionState(context, input, opened: false);

    private static int DecodeConnectionState(nint context, ConnectionStateV1* input, bool opened)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.ConnectionStatePostEnabled) return (int)NotificationStatus.HostError;
                var row = *input;
                if (row.ConnectionId < 0 || row.Reserved != 0) return (int)NotificationStatus.InvalidInput;
                if (opened) owner.Notifications.ConnectionOpened(row);
                else owner.Notifications.ConnectionClosed(row);
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }
}
