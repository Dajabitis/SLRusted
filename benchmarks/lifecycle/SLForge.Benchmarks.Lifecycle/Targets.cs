using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.SDK.Plugin;

namespace SLForge.Benchmarks.Lifecycle;

/// <summary>
/// Real production entry points named by the lifecycle cases. These are recorded
/// as type identities only; no plugin is loaded and no lifecycle operation is
/// invoked by the prepared NOT COMPARABLE path.
/// </summary>
internal static class LifecycleTargets
{
    public static string LegacyLoad =>
        $"{typeof(PluginManager<Plugin>).FullName}.Load(string, PluginImageSource), " +
        $"with {typeof(ManagedNotificationSession).FullName}.Bind(PluginGeneration, Type)";

    public static string LegacyReload =>
        $"{typeof(PluginManager<Plugin>).FullName}.Reload(string, PluginImageSource)";

    public static string LegacyUnload =>
        $"{typeof(PluginManager<Plugin>).FullName}.Unload(string)";

    public static string NextGenEnable =>
        $"{typeof(SLForge.NextGen.Runtime.Lifecycle.PluginGeneration).FullName}.Enable()";

    public static string NextGenUnload =>
        $"{typeof(SLForge.NextGen.Runtime.Lifecycle.PluginGeneration).FullName}.TryUnload(Action?)";

    public static string NextGenLease =>
        $"{typeof(GenerationLeaseRegistry).FullName}.Register(string, Action)";
}
