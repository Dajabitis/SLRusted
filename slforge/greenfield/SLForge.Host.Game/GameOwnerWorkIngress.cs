using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    // Both cold control delegates are optional as a pair for historical hosts.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int GameOwnerHasPendingWork(nint token, int* pending)
    {
        if (pending == null) return (int)GameOwnerStatus.InvalidOutput;
        try
        {
            GameOwnerStatus status = ManagedEventOwner.EnterOwnerWork(token, out var owner, out var pump);
            if (status != GameOwnerStatus.Ok) return (int)status;
            try
            {
                *pending = pump!.HasPending() ? 1 : 0;
                return (int)GameOwnerStatus.Ok;
            }
            finally { owner!.Exit(); }
        }
        catch (Exception failure)
        {
            LogError("owner-work poll failed", failure);
            return (int)GameOwnerStatus.InternalError;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int DrainGameOwnerWork(nint token)
    {
        try
        {
            GameOwnerStatus status = ManagedEventOwner.EnterOwnerWork(token, out var owner, out var pump);
            if (status != GameOwnerStatus.Ok) return (int)status;
            try
            {
                pump!.Drain();
                return (int)GameOwnerStatus.Ok;
            }
            finally { owner!.Exit(); }
        }
        catch (Exception failure)
        {
            LogError("owner-work drain failed", failure);
            return (int)GameOwnerStatus.InternalError;
        }
    }
}
