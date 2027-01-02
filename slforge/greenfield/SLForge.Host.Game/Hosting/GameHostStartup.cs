using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Packages;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [StructLayout(LayoutKind.Sequential)]
    internal struct StartupInputs
    {
        public byte* Scopes;
        public nuint ScopeBytes;
        public void* Capabilities;
        public nuint CapabilityBytes;
        public ulong FullRoutes;
    }

    /// <summary>Start a distinct managed host from the native installation's bounded UTF-8 scope inventory.</summary>
    /// <remarks>Both tokens are non-reused identities, not addresses. AlreadyBound does not transfer ownership:
    /// the rejected caller must not stop that token. After a failed fresh start check StopGameHost before releasing
    /// native resources. Invalid arguments acquire nothing. Busy or InternalError during Stop requires retaining
    /// the owner; an unacknowledged retirement is never converted into success by simply calling Stop again.</remarks>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int StartGameHostV2(nint eventToken, nint gameToken, void* services, nuint serviceBytes,
        void* inputAddress, nuint inputBytes)
    {
        if (eventToken == 0 || gameToken == 0 || eventToken == gameToken || services == null ||
            inputAddress == null || inputBytes != (nuint)sizeof(StartupInputs))
            return (int)GameOwnerStatus.InvalidOutput;
        var inputs = *(StartupInputs*)inputAddress;
        if (inputs.Scopes == null || inputs.ScopeBytes is 0 or > ManagedPackageBatch.MaxScopeBytes || inputs.FullRoutes > 1)
            return (int)GameOwnerStatus.InvalidOutput;
        // A replay of Start must never clean up the already-live owner with that token.
        if (ManagedEventOwner.Lookup(eventToken, out _) != GameOwnerStatus.UnknownOwner)
            return (int)GameOwnerStatus.AlreadyBound;

        GameHost? host = null;
        ManagedEventOwner? reservation = null;
        InstalledCapabilities? lease = null;
        try
        {
            byte[] scopes = new ReadOnlySpan<byte>(inputs.Scopes, (int)inputs.ScopeBytes).ToArray();
            var batch = ManagedPackageBatch.CaptureConfiguredForReload(scopes, typeof(Plugin));
            UsePaths(InstallationScope.Read(scopes));
            var costs = new NativePluginCost();
            host = GameHost.WithNativeReads(gameToken, services, serviceBytes, costs.Record,
                static (id, operation, error) => LogError($"plugin '{id}', {operation}", error),
                inputs.FullRoutes == 1);
            if (inputs.Capabilities != null || inputs.CapabilityBytes != 0)
            {
                lease = InstalledCapabilities.Bind(gameToken, inputs.Capabilities, inputs.CapabilityBytes);
                host.Policies = lease.Policies;
            }
            reservation = ManagedEventOwner.BeginStart(eventToken, host, costs, lease);
            var (refused, recapture) = batch.Activate(host.Plugins);
            foreach (var item in refused)
                Log(DescribeRefusal(item.Id, item.Origin, item.Reason));
            int activeCount = reservation.CompleteStart(recapture,
                inputs.FullRoutes == 1 ? request => batch.Load(host.Plugins, request) : null);
            LogInfo($"{activeCount} of {activeCount + refused.Count} plugins enabled");
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception failure)
        {
            try
            {
                if (reservation is null)
                {
                    lease?.Revoke();
                    host?.RevokeNativeReads();
                }
                else
                {
                    reservation.AbortStart();
                    GameOwnerStatus cleanup = ManagedEventOwner.StopHost(eventToken);
                    if (cleanup != GameOwnerStatus.Ok) Log($"startup cleanup requires a retry: {cleanup}.");
                }
            }
            catch (Exception cleanup) { LogError("startup cleanup requires a retry", cleanup); }
            LogError("start failed", failure);
            return (int)GameOwnerStatus.InternalError;
        }
    }

    /// <param name="scopes">The last is for this server's port. One before it is for all, next to it.</param>
    private static void UsePaths(IReadOnlyList<InstallationScope> scopes)
    {
        InstallationScope own = scopes[^1];
        Paths.Use(scopes.Count > 1 ? Path.GetDirectoryName(own.Plugins)! : own.Plugins, own.Configs, own.Data);
    }

    /// <summary>Hand every line printed from now on to the server's log.</summary>
    /// <param name="log">Takes UTF-8 text, on any thread; it stays valid for the whole process.</param>
    /// <param name="alsoPrint">Non-zero to keep printing the lines as well.</param>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static void SetServerLog(delegate* unmanaged[Cdecl]<byte*, int, void> log, int alsoPrint)
    {
        try
        {
            if (log == null) return;
            Console.SetOut(new ServerLogWriter(log, alsoPrint != 0 ? Console.Out : null));
            Console.SetError(new ServerLogWriter(log, alsoPrint != 0 ? Console.Error : null));
        }
        catch (Exception failure) { LogError("server log binding failed", failure); }
    }

    /// <summary>Bind the native owner's bounded cost registry before admitting the first event.</summary>
    /// <remarks>The callback and its separate cost token must remain valid until a successful StopGameHost.</remarks>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetGameCostSink(nint eventToken, nuint costToken,
        delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void> sink)
    {
        try
        {
            GameOwnerStatus status = ManagedEventOwner.Lookup(eventToken, out var owner);
            return (int)(status == GameOwnerStatus.Ok ? owner!.BindCosts(costToken, sink) : status);
        }
        catch (Exception failure)
        {
            LogError("cost binding failed", failure);
            return (int)GameOwnerStatus.InternalError;
        }
    }

    /// <summary>Prove once at startup that no plugin can become active on this installed host.</summary>
    /// <remarks>Any unrecognized result means that the caller must keep its normal event route.</remarks>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int TrySealEmptyRoster(nint eventToken)
    {
        try
        {
            return ManagedEventOwner.Lookup(eventToken, out var owner) == GameOwnerStatus.Ok && owner!.TrySealEmptyRoster()
                ? WireProof.SealedEmptyRoster : 0;
        }
        catch (Exception) { return 0; }
    }

    /// <summary>Close admission, retire this host's actual generations, revoke native services, then release its token.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int StopGameHost(nint eventToken)
    {
        try { return (int)ManagedEventOwner.StopHost(eventToken); }
        catch (Exception failure)
        {
            LogError("shutdown incomplete", failure);
            return (int)GameOwnerStatus.InternalError;
        }
    }

    internal static void LogError(string operation, Exception error)
    {
        try { Console.Error.WriteLine($"SLForge: {operation}: {error}"); }
        catch (Exception) { Log(operation + ": exception details unavailable."); }
    }

    /// <summary>"refused 7777/Hello.zip (example.hello): reason", without the ID when the package could not tell it.</summary>
    private static string DescribeRefusal(string? id, string origin, string reason)
    {
        string scope = Path.GetFileName(Path.GetDirectoryName(origin)) ?? "";
        string plugin = id is null ? "" : $" ({id})";
        return $"refused {scope}/{Path.GetFileName(origin)}{plugin}: {reason}";
    }

    private static void Log(string message)
    {
        try { Console.Error.WriteLine("SLForge: " + message); }
        catch (Exception) { /* Diagnostic transport cannot own or extend a plugin lifetime. */ }
    }

    private static void LogInfo(string message)
    {
        try { Console.Out.WriteLine("[SLForge] INFO: " + message); }
        catch (Exception) { /* Diagnostic transport cannot own or extend a plugin lifetime. */ }
    }

    internal static void LogEnabled(Plugin plugin)
    {
        string about;
        try { about = Describe(plugin.Name, plugin.Version, plugin.Author, plugin.GetType().Assembly.GetName().Name); }
        // These are the plugin's own code. It runs already, so a bad name must not stop it.
        catch (Exception) { about = plugin.Id; }
        LogInfo("Enabled " + about);
    }

    /// <summary>"Hello 1.2.0 by Someone". The compiler writes the assembly name as the author when none is set.</summary>
    internal static string Describe(string name, Version version, string author, string? assembly)
    {
        string number = version is { Build: >= 0, Revision: 0 } ? version.ToString(3) : version.ToString();
        string by = string.IsNullOrWhiteSpace(author) || author == assembly ? "" : $" by {author}";
        return $"{name} {number}{by}".ReplaceLineEndings(" ");
    }
}
