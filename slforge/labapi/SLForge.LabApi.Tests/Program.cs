using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;

// A reload of the bridge has to free the old bridge and the old plugins, also those that clean up nothing.
// `dotnet run -c Release --project slforge/labapi/SLForge.LabApi.Tests`

const int Reloads = 4;
const BindingFlags Any = BindingFlags.Static | BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

string root = Directory.CreateTempSubdirectory("slforge-labapi-").FullName;
try
{
    string plugins = Directory.CreateDirectory(Path.Combine(root, "plugins", "7777")).FullName;
    File.Copy(typeof(BridgeContext).Assembly.Location, Path.Combine(plugins, "Untidy.dll"));

    List<(string Name, WeakReference Context)> gone = [];
    HashSet<string> measured = [];
    HashSet<Guid> copies = [];
    for (int i = 0; i < Reloads; i++)
        gone.AddRange(LoadAndUnload(root, measured, copies));
    if (!measured.SetEquals(new[] { "Enable", "Forever", "Once" }.Select(method => $"SLForge.LabApi.Tests: UntidyPlugin.{method}()")))
    {
        Console.WriteLine($"FAIL: measured {string.Join(", ", measured)}");
        return 1;
    }
    // Harmony finds the method of a patch by the id of its file. With the same id it may take the old copy.
    if (copies.Count != Reloads)
    {
        Console.WriteLine($"FAIL: {Reloads} copies of the plugin have {copies.Count} ids");
        return 1;
    }
    // Harmony holds on to the last method it has patched, until it patches another one.
    gone.RemoveRange(gone.Count - 2, 2);
    // An unloaded context takes several collections, one for each thing that has a finalizer.
    for (int i = 0; i < 20 && gone.Any(one => one.Context.IsAlive); i++)
    {
        GC.Collect();
        GC.WaitForPendingFinalizers();
    }
    string[] left = [.. gone.Where(one => one.Context.IsAlive).Select(one => one.Name)];
    Console.WriteLine(left.Length == 0 ? $"PASS: {Reloads} reloads left no old copy in memory" : $"FAIL: still in memory: {string.Join(", ", left.CountBy(name => name).Select(one => $"{one.Key} x{one.Value}"))}");
    return left.Length == 0 ? 0 : 1;
}
finally { Directory.Delete(root, recursive: true); }

// Nothing of the bridge may stay in a variable of the caller.
[MethodImpl(MethodImplOptions.NoInlining)]
static (string, WeakReference)[] LoadAndUnload(string root, HashSet<string> measured, HashSet<Guid> copies)
{
    BridgeContext context = new();
    Assembly bridge = context.LoadFromAssemblyName(new("SLForge.LabApi"));
    Assembly labApi = context.LoadFromAssemblyName(new("LabApi"));
    labApi.GetType("LabApi.Features.Wrappers.Server", true)!.GetProperty("Port", Any)!.SetValue(null, (ushort)7777);
    labApi.GetType("LabApi.Loader.Features.Paths.PathManager", true)!.GetMethod("Use", Any)!.Invoke(null, [root]);

    // A line names LabAPI and the plugin once, also when the plugin writes its own name.
    MethodInfo line = labApi.GetType("LabApi.Features.Console.Logger", true)!.GetMethod("Line", Any)!;
    foreach ((string source, string text, string expected) in new[]
    {
        ("BetterCoin", "[BetterCoin] Registered 38 effects.", "[SLForge:LabAPI] INFO: [BetterCoin] Registered 38 effects."),
        ("BetterCoin", "Registered 38 effects.", "[SLForge:LabAPI] INFO: [BetterCoin] Registered 38 effects."),
        ("BetterCoin", "[Other] text", "[SLForge:LabAPI] INFO: [BetterCoin] [Other] text"),
        ("LabAPI", "Enabled a plugin", "[SLForge:LabAPI] INFO: Enabled a plugin"),
    })
    {
        string written = (string)line.Invoke(null, [source, "INFO", text])!;
        if (written != expected)
            throw new InvalidOperationException($"The log line is \"{written}\" instead of \"{expected}\"");
    }

    // How long the coroutines of the plugin take is told apart, also for one that the other one starts.
    Type meter = context.LoadFromAssemblyName(new("UnityEngine.CoreModule")).GetType("UnityEngine.PluginMeter", true)!;
    meter.GetField("Report", Any)!.SetValue(null, (Action<string, string, long>)((plugin, operation, _) => { measured.Add($"{plugin}: {operation}"); }));

    // The commands are the server's. This plugin has none.
    Type loaderType = bridge.GetType("SLForge.LabApi.PluginLoader", true)!;
    object loader = Activator.CreateInstance(loaderType, Any, null, [null], null)!;
    loaderType.GetMethod("LoadAll", Any)!.Invoke(loader, null);
    if (((System.Collections.ICollection)loaderType.GetField("_enabled", Any)!.GetValue(loader)!).Count != 1)
        throw new InvalidOperationException("The test plugin was not enabled");
    AssemblyLoadContext plugins = AssemblyLoadContext.All.Last(one => one.Name == "LabAPI plugins");
    copies.Add(plugins.Assemblies.Single(one => one.GetName().Name == "SLForge.LabApi.Tests").ManifestModule.ModuleVersionId);

    Type entry = bridge.GetType("SLForge.LabApi.LabApiPlugin", true)!;
    object plugin = Activator.CreateInstance(entry)!;
    entry.GetField("_loader", Any)!.SetValue(plugin, loader);
    entry.GetMethod("OnDisabled", Any)!.Invoke(plugin, null);
    context.Unload();
    return [("the bridge", new WeakReference(context)), ("its plugins", new WeakReference(plugins))];
}

/// <summary>The bridge as the server loads it. The SDK is shared with the server.</summary>
internal sealed class BridgeContext() : AssemblyLoadContext("bridge", isCollectible: true)
{
    private static readonly string Folder = typeof(BridgeContext).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
        .First(data => data.Key == "BridgeFolder").Value!;

    protected override Assembly? Load(AssemblyName name)
    {
        string file = Path.Combine(Folder, $"{name.Name}.dll");
        return name.Name != "SLForge.SDK" && File.Exists(file) ? LoadFromStream(new MemoryStream(File.ReadAllBytes(file))) : null;
    }
}
