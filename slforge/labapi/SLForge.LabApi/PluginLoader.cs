extern alias sdk;
using System.Reflection;
using LabApi.Features;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using LabApi.Loader;
using LabApi.Loader.Features.Paths;
using LabApi.Loader.Features.Plugins;
using LabApi.Loader.Features.Plugins.Configuration;
using LabApi.Loader.Features.Plugins.Enums;
using LabApi.Loader.Features.Yaml;
using BaseChamber = MapGeneration.Distributors.LockerChamber;
using BaseLocker = MapGeneration.Distributors.Locker;
using SdkPlugin = sdk::SLForge.SDK.Plugin;

namespace SLForge.LabApi;

/// <summary>Loads, enables and disables the plugins. One that fails does not stop the others.</summary>
internal sealed class PluginLoader(SdkPlugin.IPluginCommands commands)
{
    private const int NamedMissing = 5;

    private readonly List<(Plugin Plugin, List<IDisposable> Commands)> _enabled = [];
    private PluginAssemblies? _assemblies;

    private static void Log(string level, string message) => Logger.Write("LabAPI", level, message);

    /// <summary>DLLs of the server's own folder, then of the one for every server.</summary>
    private static List<string> FilesOf(DirectoryInfo folder) =>
        [.. new[] { Server.Port.ToString(), "global" }.SelectMany(scope => folder.CreateSubdirectory(scope)
            .EnumerateFiles("*.dll").Select(file => file.FullName).Order(StringComparer.Ordinal))];

    public void LoadAll()
    {
        List<string> files = FilesOf(PathManager.Plugins);
        _assemblies = new PluginAssemblies(files.Concat(FilesOf(PathManager.Dependencies)));
        List<Plugin> plugins = [];
        foreach (string file in files)
        {
            try { plugins.AddRange(Open(file)); }
            catch (Exception e) { Log("ERROR", $"{Path.GetFileName(file)} could not be loaded: {Explain(e)}"); }
        }
        // `OrderBy` keeps the files' order within a priority.
        foreach (Plugin plugin in plugins.OrderBy(plugin => plugin.Priority))
        {
            Logger.Running = plugin.GetType().Assembly.GetName().Name;
            try { Enable(plugin); }
            catch (Exception e) { Log("ERROR", $"{plugin.Name} could not be enabled: {Explain(e)}"); }
            Logger.Running = null;
        }
        HarmonyPatches.Refresh();
        InventorySystem.Inventory.IsRead = _assemblies.Assemblies.Any(assembly => PluginAssemblies.Reads(assembly,
            nameof(InventorySystem.InventoryInfo), nameof(InventorySystem.InventoryInfo.Items), nameof(InventorySystem.InventoryInfo.ReserveAmmo)));
        BaseLocker.IsContentRead = _assemblies.Assemblies.Any(assembly => PluginAssemblies.Reads(assembly,
            "LockerChamber", nameof(BaseChamber.Content), nameof(BaseChamber.WasEverOpened)));
        Log("INFO", $"{_enabled.Count} of {files.Count} plugins enabled{(files.Count == 0 ? $" ({PathManager.Plugins.FullName} is empty)" : "")}");
    }

    private IEnumerable<Plugin> Open(string file)
    {
        Assembly assembly = _assemblies!.Open(file);
        List<string> missing = PluginAssemblies.Missing(assembly);
        if (missing.Count > 0)
        {
            string more = missing.Count > NamedMissing ? $" and {missing.Count - NamedMissing} more" : string.Empty;
            Log("WARN", $"{Path.GetFileName(file)} uses things the bridge does not have yet: {string.Join(", ", missing.Take(NamedMissing))}{more}");
        }
        Type[] entries = [.. TypesOf(assembly).Where(type => !type.IsAbstract && typeof(Plugin).IsAssignableFrom(type))];
        if (entries.Length == 0)
            throw new NotSupportedException(missing.Count > 0 ? "its plugin class needs what is missing" : "it has no LabAPI plugin class");
        foreach (Type type in entries)
        {
            var plugin = (Plugin)Activator.CreateInstance(type)!;
            plugin.FilePath = file;
            yield return plugin;
        }
    }

    private static IEnumerable<Type> TypesOf(Assembly assembly)
    {
        try { return assembly.GetTypes(); }
        // The rest of the plugin may do without them.
        catch (ReflectionTypeLoadException partial) { return partial.Types.OfType<Type>(); }
    }

    private void Enable(Plugin plugin)
    {
        // A file that cannot be read must not turn on what it may have turned off.
        if (!plugin.TryLoadConfig("properties.yml", out Properties? properties))
            throw new InvalidDataException("its properties.yml cannot be read");
        plugin.Properties = properties;
        if (!properties.IsEnabled)
            return;
        if (plugin.RequiredApiVersion.Major != LabApiProperties.CurrentVersion.Major && properties.UnsupportedLoading != OptionalBoolean.True)
            throw new NotSupportedException($"it is for LabAPI {plugin.RequiredApiVersion}, the bridge follows {LabApiProperties.CompiledVersion}");

        plugin.LoadConfigs();
        List<IDisposable> registered = LabCommand.Register(commands, TypesOf(plugin.GetType().Assembly), problem => Log("ERROR", $"{plugin.Name}: {problem}"));
        HarmonyPatches.Running = plugin.GetType().Assembly;
        try
        {
            using (UnityEngine.PluginMeter.Measure(UnityEngine.PluginMeter.NameOf(plugin.GetType()), $"{UnityEngine.PluginMeter.Describe(plugin.GetType())}.Enable()"))
                plugin.Enable();
        }
        catch
        {
            registered.ForEach(command => command.Dispose());
            throw;
        }
        finally { HarmonyPatches.Running = null; }
        _enabled.Add((plugin, registered));
        Log("INFO", $"Enabled {plugin.Name} {plugin.Version} by {plugin.Author}");
    }

    public void UnloadAll()
    {
        foreach (var (plugin, registered) in Enumerable.Reverse(_enabled))
        {
            registered.ForEach(command => command.Dispose());
            Logger.Running = plugin.GetType().Assembly.GetName().Name;
            try { plugin.Disable(); }
            catch (Exception e) { Log("ERROR", $"{plugin.Name} failed to disable: {Explain(e)}"); }
            Logger.Running = null;
        }
        _enabled.Clear();
        InventorySystem.Inventory.IsRead = BaseLocker.IsContentRead = false;
        InventorySystem.InventoryExtensions.Forget();
        try
        {
            if (_assemblies is not null)
                HarmonyPatches.Remove(_assemblies);
        }
        catch (Exception e) { Log("ERROR", $"Some Harmony patches could not be taken back: {Explain(e)}"); }
        YamlConfigParser.Forget();
        _assemblies?.Unload();
        _assemblies = null;
    }

    /// <summary>The cause in one line, without the wrappers that reflection and static constructors add.</summary>
    public static string Explain(Exception error)
    {
        // Harmony's exceptions say only that a patch failed.
        while ((error is TargetInvocationException or TypeInitializationException || error.GetType().Name == "HarmonyException")
               && error.InnerException is { } inner)
            error = inner;
        // The runtime wraps what the load context threw.
        if (error is FileLoadException or FileNotFoundException && error.InnerException is NotSupportedException cause)
            error = cause;
        return error is MissingMemberException or TypeLoadException or FileNotFoundException or NotSupportedException or InvalidDataException
            ? error.Message
            : error.ToString();
    }
}
