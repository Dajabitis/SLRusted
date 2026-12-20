using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed class GameHost
{
    private readonly NativeGameServices? nativeServices;
    private readonly GameEventInterest? eventInterest;

    public GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>> bind, Action<string, string, long> recordCost,
        Action<string, string, Exception> recordFailure)
        : this(bind ?? throw new ArgumentNullException(nameof(bind)), null, recordCost, recordFailure)
    {
    }

    private GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>>? bind, NativeGameServices? native,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure)
    {
        PluginNotifications.SealAndGetCount();
        nativeServices = native;
        Plugins = new PluginManager<Plugin>(bind ?? BindNativeSession);
        if (native?.HasEventInterestPublisher == true)
            eventInterest = new GameEventInterest(Plugins, native, recordFailure);
        Notifications = new GameNotifications(Plugins, recordCost, recordFailure, eventInterest);
        OwnerWork = new OwnerWorkPump(Plugins, recordCost, recordFailure);
    }

    private IPluginSession<Plugin> BindNativeSession(PluginGeneration generation, Type type) =>
        ManagedNotificationSession.Bind(generation, type, nativeServices, eventInterest);

    /// <summary>Bind the trusted provider's immutable table and opaque game token on its owner thread.</summary>
    /// <remarks>Reads end at RevokeNativeReads. An event-interest publisher lives until its event owner retires. Only this call needs the table bytes.</remarks>
    public static unsafe GameHost WithNativeReads(nint gameToken, void* table, nuint availableBytes,
        Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure)
    {
        var native = new NativeGameServices(gameToken, table, availableBytes);
        return new GameHost(null, native, recordCost, recordFailure);
    }

    /// <summary>Stop plugin reads before the native owner releases its services. Notifications remain separate.</summary>
    public void RevokeNativeReads() => nativeServices?.Revoke();

    public PluginManager<Plugin> Plugins { get; }
    public GameNotifications Notifications { get; }
    internal OwnerWorkPump OwnerWork { get; }
}
