using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed class GameHost
{
    private NativeGameServices? nativeServices;

    public GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>> bind, Action<string, string, long> recordCost,
        Action<string, string, Exception> recordFailure)
    {
        PluginNotifications.SealAndGetCount();
        Plugins = new PluginManager<Plugin>(bind);
        Notifications = new GameNotifications(Plugins, recordCost, recordFailure);
    }

    /// <summary>Bind the trusted provider's immutable table and opaque game token on its owner thread.</summary>
    /// <remarks>The provider keeps the callbacks alive until RevokeNativeReads returns. The table bytes need only live through this call.</remarks>
    public static unsafe GameHost WithNativeReads(nint gameToken, void* table, nuint availableBytes,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure)
    {
        var native = new NativeGameServices(gameToken, table, availableBytes);
        return new GameHost((generation, type) => ManagedNotificationSession.Bind(generation, type, native), recordCost, recordFailure)
        {
            nativeServices = native
        };
    }

    /// <summary>Stop plugin reads before the native owner releases its services. Notifications remain separate.</summary>
    public void RevokeNativeReads() => nativeServices?.Revoke();

    public PluginManager<Plugin> Plugins { get; }
    public GameNotifications Notifications { get; }
}
