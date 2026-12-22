using System.Runtime.InteropServices;
using SLForge.Host.Game;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.Game;

/// <summary>Owner-held lease for live SDK tables and native service dispatch.</summary>
internal sealed unsafe class InstalledCapabilities
{
    private static InstalledCapabilities? current;

    [StructLayout(LayoutKind.Sequential)]
    private struct Table
    {
        public uint Bytes;
        public uint Version;
        public nint ServiceToken;
        public nint Call;
        public nint Drain;
        public nint Negotiated;
        public nint RegisterPolicy;
        public GameApiNative Game;
        public PlayerApiNative Player;
        public GameplayApiNative Gameplay;
        public WorldApiNative World;
        public PlayerViewApiNative View;
        public PrivatePointLightApiNative PointLight;
    }

    internal GamePolicyRegistry Policies { get; }
    private InstalledCapabilities(GamePolicyRegistry policies) => Policies = policies;

    internal static InstalledCapabilities Bind(nint gameToken, void* address, nuint bytes)
    {
        if (address == null || bytes != (nuint)sizeof(Table))
            throw new InvalidDataException("Invalid Greenfield capability extent.");
        var table = *(Table*)address;
        if (table.Bytes != bytes || table.Version != 3 || table.Game.Ctx != gameToken ||
            table.ServiceToken == 0 || table.ServiceToken == gameToken ||
            table.Call == 0 || table.Drain == 0 || table.Negotiated == 0 || table.RegisterPolicy == 0)
            throw new InvalidDataException("Invalid Greenfield capability owner or version.");

        var lease = new InstalledCapabilities(new GamePolicyRegistry(table.ServiceToken, table.RegisterPolicy));
        if (Interlocked.CompareExchange(ref current, lease, null) is not null)
            throw new InvalidOperationException("Greenfield live capabilities already have an installed owner.");
        try
        {
            if (Volatile.Read(ref SlForgeGame.ApiReady) != 0 || SlForgeNative.Call != null || SlForgeNative.Drain != null)
                throw new InvalidOperationException("The SDK native capability table is already configured.");
        }
        catch
        {
            Interlocked.CompareExchange(ref current, null, lease);
            throw;
        }
        try
        {
            SlForgeGame.SetApi(table.Game);
            SlForgeGame.SetPlayerApi(table.Player);
            SlForgeGame.SetGameplayApi(table.Gameplay);
            SlForgeGame.SetWorldApi(table.World);
            SlForgeGame.SetPlayerViewApi(table.View);
            SlForgeGame.SetPrivatePointLightApi(table.PointLight);
            SlForgeNative.Configure(table.Call, table.Drain, table.ServiceToken);
            NegotiatedService.Configure(table.Negotiated, table.ServiceToken);
            return lease;
        }
        catch
        {
            lease.Revoke();
            throw;
        }
    }

    internal void Revoke()
    {
        if (!ReferenceEquals(Volatile.Read(ref current), this)) return;
        try
        {
            NegotiatedService.Reset();
            SlForgeNative.Reset();
            SlForgeGame.Reset();
        }
        finally { Interlocked.CompareExchange(ref current, null, this); }
    }
}
