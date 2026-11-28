using System.Reflection;
using System.Runtime.Loader;
using System.Text.Json;
using SLForge.SDK;

// stdout is reserved for protocol responses. Plugin Console.WriteLine goes to stderr.
var protocol = Console.Out;
Console.SetOut(Console.Error);
using var manager = new PluginManager();
string? line;
while ((line = Console.ReadLine()) is not null)
{
    object response;
    var shutdown = false;
    try
    {
        using var json = JsonDocument.Parse(line);
        var root = json.RootElement;
        var command = root.GetProperty("command").GetString();
        var id = root.TryGetProperty("id", out var idValue) ? idValue.GetString() : null;
        response = command switch
        {
            "load" => manager.Load(root.GetProperty("directory").GetString() ?? ""),
            "unload" => manager.Unload(id ?? ""),
            "list" => new { ok = true, plugins = manager.Ids },
            "shutdown" => new { ok = shutdown = true },
            _ => new { ok = false, error = "unknown command" }
        };
    }
    catch (Exception ex)
    {
        response = new { ok = false, error = ex.GetBaseException().Message };
    }
    protocol.WriteLine(JsonSerializer.Serialize(response));
    protocol.Flush();
    if (shutdown) break;
}

sealed record Manifest(string Id, string EntryAssembly, string EntryType, int ApiVersion);

sealed class PluginManager : IDisposable
{
    readonly Dictionary<string, LoadedPlugin> plugins = new(StringComparer.Ordinal);
    public string[] Ids => plugins.Keys.Order(StringComparer.Ordinal).ToArray();

    public object Load(string directory)
    {
        var dir = Path.GetFullPath(directory);
        var manifest = JsonSerializer.Deserialize<Manifest>(File.ReadAllText(Path.Combine(dir, "plugin.json")),
            new JsonSerializerOptions { PropertyNameCaseInsensitive = true }) ?? throw new InvalidDataException("Empty manifest");
        if (string.IsNullOrWhiteSpace(manifest.Id) || string.IsNullOrWhiteSpace(manifest.EntryAssembly) || string.IsNullOrWhiteSpace(manifest.EntryType))
            throw new InvalidDataException("Manifest requires id, entryAssembly and entryType");
        if (manifest.ApiVersion != 1) throw new InvalidDataException("Unsupported SDK API version");
        if (plugins.ContainsKey(manifest.Id)) throw new InvalidOperationException("Duplicate plugin ID");
        if (Path.GetFileName(manifest.EntryAssembly) != manifest.EntryAssembly)
            throw new InvalidDataException("Entry assembly must be a file name");
        var assemblyPath = Path.Combine(dir, manifest.EntryAssembly);
        var context = new PluginContext(assemblyPath);
        Plugin? instance = null;
        try
        {
            var assembly = context.LoadFromAssemblyPath(assemblyPath);
            var type = assembly.GetType(manifest.EntryType, throwOnError: true)!;
            if (Activator.CreateInstance(type) is not Plugin plugin) throw new InvalidDataException("Entry type is not an SDK plugin");
            instance = plugin;
            plugin.OnEnabled();
            plugins.Add(manifest.Id, new LoadedPlugin(context, plugin));
            return new { ok = true, id = manifest.Id };
        }
        catch
        {
            if (instance is not null) { try { instance.OnDisabled(); } catch (Exception ex) { Console.Error.WriteLine(ex); } }
            context.Unload();
            throw;
        }
    }

    public object Unload(string id)
    {
        if (!plugins.Remove(id, out var plugin)) throw new KeyNotFoundException("Plugin is not loaded");
        try { plugin.Instance.OnDisabled(); }
        finally { plugin.Context.Unload(); }
        return new { ok = true, id };
    }

    public void Dispose()
    {
        foreach (var id in Ids)
            try { Unload(id); } catch (Exception ex) { Console.Error.WriteLine(ex); }
    }
}

sealed record LoadedPlugin(PluginContext Context, Plugin Instance);

sealed class PluginContext : AssemblyLoadContext
{
    readonly AssemblyDependencyResolver resolver;
    readonly string directory;
    public PluginContext(string assembly) : base(isCollectible: true)
    {
        resolver = new AssemblyDependencyResolver(assembly);
        directory = Path.GetDirectoryName(assembly)!;
    }
    protected override Assembly? Load(AssemblyName name)
    {
        if (name.Name == typeof(Plugin).Assembly.GetName().Name) return typeof(Plugin).Assembly;
        var path = resolver.ResolveAssemblyToPath(name);
        if (path is null && name.Name is not null)
        {
            var local = Path.Combine(directory, name.Name + ".dll");
            if (File.Exists(local)) path = local;
        }
        return path is null ? null : LoadFromAssemblyPath(path);
    }
    protected override IntPtr LoadUnmanagedDll(string name)
    {
        var path = resolver.ResolveUnmanagedDllToPath(name);
        return path is null ? IntPtr.Zero : LoadUnmanagedDllFromPath(path);
    }
}
