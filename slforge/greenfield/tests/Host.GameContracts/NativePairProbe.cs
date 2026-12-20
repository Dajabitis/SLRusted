using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Exceptions;

namespace SLForge.Greenfield.GameContracts;

/// <summary>Single-plugin test composition. A native test resolves every entry from this assembly's component context.</summary>
public static unsafe class NativePairProbe
{
    private const string PluginId = "fixture.ready-view";
    [ThreadStatic] private static AttachedProbe? current;

    private sealed class AttachedProbe(nint token, GameHost host, Program.ReadView read)
    {
        internal nint Token { get; } = token;
        internal GameHost Host { get; } = host;
        internal Program.ReadView Read { get; } = read;
        internal bool Retired { get; set; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int AttachProbe(nint eventToken, nint gameToken, void* services, nuint bytes)
    {
        if (eventToken == 0 || gameToken == 0 || eventToken == gameToken || services == null)
            return (int)GameOwnerStatus.InvalidOutput;
        if (current is not null || ManagedEventOwner.Lookup(eventToken, out _) != GameOwnerStatus.UnknownOwner)
            return (int)GameOwnerStatus.BusyRetiring;
        GameHost? host = null;
        bool loaded = false;
        try
        {
            host = GameHost.WithNativeReads(gameToken, services, bytes,
                static (_, _, _) => { }, static (id, operation, error) => Console.Error.WriteLine($"{id}: {operation}: {error}"));
            host.Plugins.Load(PluginId, Program.CreateProbeSource(typeof(ReadyViewProbe)));
            loaded = true;
            var fixture = new AttachedProbe(eventToken, host, Program.BindReadyRead(host, PluginId));
            ManagedEventOwner.Attach(eventToken, host.Notifications);
            current = fixture;
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception error)
        {
            try
            {
                if (loaded) host!.Plugins.Unload(PluginId);
            }
            catch (Exception cleanup) { Console.Error.WriteLine(cleanup); }
            finally
            {
                try { host?.RevokeNativeReads(); }
                catch (Exception cleanup) { Console.Error.WriteLine(cleanup); }
            }
            Console.Error.WriteLine(error);
            return (int)GameOwnerStatus.InternalError;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int GetEvents(nint eventToken, void* destination, nuint capacity)
    {
        if (current is not { } fixture || fixture.Token != eventToken)
            return (int)GameOwnerStatus.UnknownOwner;
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        return get(eventToken, destination, capacity);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int Retire(nint eventToken)
    {
        // This fixture never retires another instance, even if its native caller supplies a different valid token.
        if (current is not { } fixture || fixture.Token != eventToken)
            return (int)GameOwnerStatus.UnknownOwner;
        delegate* unmanaged[Cdecl]<nint, int> retire = &GameIngress.RetireGameEvents;
        int status = retire(eventToken);
        if (status == (int)GameOwnerStatus.Ok) fixture.Retired = true;
        return status;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int ReadFromPlugin(nint eventToken, uint id, uint generation, void* destination)
    {
        if (destination == null) return (int)ReadStatus.InvalidArgument;
        try
        {
            if (current is not { Retired: false } fixture || fixture.Token != eventToken ||
                !ManagedEventOwner.TryEnter(eventToken, out var owner))
                return (int)ReadStatus.ContextRejected;
            try
            {
                // This lease protects the managed fixture against retirement; only Rust can authorize a game-state read.
                using var active = fixture.Host.Plugins.EnterCallbacks();
                if (active.Count != 1 || active[0].Owner.Id != PluginId)
                    return (int)ReadStatus.ContextRejected;
                if (!fixture.Read(id, generation, out var position))
                {
                    if (position != Vector3.Zero) throw new InvalidDataException("A failed public read exposed data.");
                    return (int)ReadStatus.Unavailable;
                }
                *(Vec3f*)destination = new Vec3f { X = position.X, Y = position.Y, Z = position.Z };
                return (int)ReadStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (GameApiUnavailableException) { return (int)ReadStatus.ContextRejected; }
        catch (GameApiArgumentException) { return (int)ReadStatus.InvalidArgument; }
        catch (GameApiCallException error) { return error.NativeStatus; }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return 5;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int FinishProbe(nint eventToken)
    {
        if (current is not { } fixture || fixture.Token != eventToken)
            return (int)GameOwnerStatus.UnknownOwner;
        if (!fixture.Retired || ManagedEventOwner.Lookup(eventToken, out _) != GameOwnerStatus.UnknownOwner)
            return (int)GameOwnerStatus.BusyRetiring;
        try
        {
            fixture.Host.RevokeNativeReads();
            fixture.Host.Plugins.Unload(PluginId);
            current = null;
            return (int)GameOwnerStatus.Ok;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error);
            return (int)GameOwnerStatus.InternalError;
        }
    }
}
