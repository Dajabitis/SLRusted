using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed class GameHost
{
    public GameHost(Func<PluginGeneration, Type, IPluginSession<Plugin>> bind, Action<string, string, long> recordCost,
        Action<string, string, Exception> recordFailure)
    {
        PluginNotifications.SealAndGetCount();
        Plugins = new PluginManager<Plugin>(bind);
        Notifications = new GameNotifications(Plugins, recordCost, recordFailure);
    }

    public PluginManager<Plugin> Plugins { get; }
    public GameNotifications Notifications { get; }
}
