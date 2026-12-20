using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Host.Game;
using SLForge.Host.Packages;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    /// <summary>Start a distinct managed host from the native installation's bounded UTF-8 scope inventory.</summary>
    /// <remarks>Both tokens are non-reused identities, not addresses. AlreadyBound does not transfer ownership:
    /// the rejected caller must not stop that token. After a failed fresh start check StopGameHost before releasing
    /// native resources. Busy or InternalError requires retaining the owner for a later retry.</remarks>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int StartGameHost(nint eventToken, nint gameToken, void* services, nuint serviceBytes,
        byte* scopesUtf8, nuint scopeBytes)
    {
        if (eventToken == 0 || gameToken == 0 || eventToken == gameToken || services == null ||
            scopesUtf8 == null || scopeBytes is 0 or > ManagedPackageBatch.MaxScopeBytes)
            return (int)GameOwnerStatus.InvalidOutput;
        // A replay of Start must never clean up the already-live owner with that token.
        if (ManagedEventOwner.Lookup(eventToken, out _) != GameOwnerStatus.UnknownOwner)
            return (int)GameOwnerStatus.AlreadyBound;

        GameHost? host = null;
        ManagedEventOwner? reservation = null;
        try
        {
            byte[] scopes = new ReadOnlySpan<byte>(scopesUtf8, (int)scopeBytes).ToArray();
            ManagedPackageBatch batch = ManagedPackageBatch.CaptureConfigured(scopes, typeof(Plugin));
            host = GameHost.WithNativeReads(gameToken, services, serviceBytes, static (_, _, _) => { },
                static (id, operation, error) => Log($"plugin '{id}', {operation}: {error}"));
            reservation = ManagedEventOwner.BeginStart(eventToken, host);
            var refused = batch.LoadAvailable(host.Plugins);
            foreach (var item in refused)
                Log($"refused '{item.Id ?? "<unknown>"}' in '{item.Origin}': {item.Reason}");
            if (host.Plugins.HasPendingRetirements)
                throw new InvalidOperationException("An unsuccessful plugin activation still owns resources.");
            int activeCount;
            using (var active = host.Plugins.EnterCallbacks()) activeCount = active.Count;
            reservation.CompleteStart();
            Log($"started: {activeCount} active, {refused.Count} refused.", information: true);
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception failure)
        {
            Log($"start failed: {failure}");
            try
            {
                if (reservation is null) host?.RevokeNativeReads();
                else
                {
                    reservation.AbortStart();
                    GameOwnerStatus cleanup = ManagedEventOwner.StopHost(eventToken);
                    if (cleanup != GameOwnerStatus.Ok) Log($"startup cleanup requires a retry: {cleanup}.");
                }
            }
            catch (Exception cleanup) { Log($"startup cleanup requires a retry: {cleanup}"); }
            return (int)GameOwnerStatus.InternalError;
        }
    }

    /// <summary>Close admission, retire this host's actual generations, revoke native services, then release its token.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int StopGameHost(nint eventToken)
    {
        try { return (int)ManagedEventOwner.StopHost(eventToken); }
        catch (Exception failure)
        {
            Log($"shutdown incomplete: {failure}");
            return (int)GameOwnerStatus.InternalError;
        }
    }

    private static void Log(string message, bool information = false)
    {
        try { (information ? Console.Out : Console.Error).WriteLine("SLForge: " + message); }
        catch (Exception) { /* Diagnostic transport cannot own or extend a plugin lifetime. */ }
    }
}
