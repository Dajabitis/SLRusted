using System.Reflection;
using System.Runtime.Loader;
using System.Text.Json;
using System.Text.Json.Nodes;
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
    long? requestId = null;
    try
    {
        using var json = JsonDocument.Parse(line);
        var root = json.RootElement;
        var command = root.GetProperty("command").GetString();
        var id = root.TryGetProperty("id", out var idValue) ? idValue.GetString() : null;
        var versioned = root.TryGetProperty("version", out var version);
        if (versioned) requestId = root.GetProperty("requestId").GetInt64();
        if (versioned && version.GetInt32() != 1) throw new InvalidDataException("Unsupported protocol version");
        response = command switch
        {
            "hello" => new { ok = true, protocol = 1 },
            "load" => manager.Load(root.GetProperty("directory").GetString() ?? ""),
            "unload" => manager.Unload(id ?? ""),
            "reload" => manager.Reload(id ?? ""),
            "list" => new { ok = true, plugins = manager.Ids },
            "playerAdded" => manager.PlayerEvent(root, "added"),
            "playerJoined" => manager.PlayerEvent(root, "joined"),
            "playerLeaving" => manager.PlayerEvent(root, "leaving"),
            "beforeDamage" => manager.BeforeDamage(root),
            "shutdown" => manager.Shutdown(ref shutdown),
            _ => new { ok = false, error = "unknown command" }
        };
    }
    catch (Exception ex)
    {
        response = new { ok = false, error = ex.GetBaseException().Message };
    }
    if (requestId is not null)
    {
        var result = JsonSerializer.SerializeToNode(response)!.AsObject();
        result["version"] = 1;
        result["requestId"] = requestId.Value;
        response = result;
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
            plugins.Add(manifest.Id, new LoadedPlugin(context, plugin, dir));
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

    public object Reload(string id)
    {
        if (!plugins.TryGetValue(id, out var plugin)) throw new KeyNotFoundException("Plugin is not loaded");
        var directory = plugin.Directory;
        Unload(id);
        return Load(directory);
    }

    public object Shutdown(ref bool shutdown)
    {
        Dispose();
        shutdown = true;
        return new { ok = true };
    }

    public object PlayerEvent(JsonElement root, string kind)
    {
        var player = new PlayerEvent(root.GetProperty("connectionId").GetInt32(),
            root.GetProperty("netId").GetUInt32(), root.GetProperty("playerId").GetInt32());
        foreach (var id in Ids)
        {
            try
            {
                if (kind == "added") plugins[id].Instance.OnPlayerAdded(player);
                else if (kind == "joined") plugins[id].Instance.OnPlayerJoined(player);
                else plugins[id].Instance.OnPlayerLeaving(player);
            }
            catch (Exception ex) { Console.Error.WriteLine($"Plugin {id} player event: {ex}"); }
        }
        return new { ok = true };
    }

    public object BeforeDamage(JsonElement root)
    {
        var victim = root.GetProperty("victim").GetInt32();
        var attackerValue = root.GetProperty("attacker");
        int? attacker = attackerValue.ValueKind == JsonValueKind.Null ? null : attackerValue.GetInt32();
        var damage = root.GetProperty("damage").GetDouble();
        var cancelled = root.GetProperty("cancelled").GetBoolean();
        foreach (var id in Ids)
        {
            var args = new BeforeDamageEvent(victim, attacker, damage, cancelled);
            try
            {
                plugins[id].Instance.OnBeforeDamage(args);
                damage = args.Damage;
                cancelled = args.IsCancelled;
            }
            catch (Exception ex) { Console.Error.WriteLine($"Plugin {id} damage event: {ex}"); }
        }
        return new { ok = true, damage, cancelled };
    }

    public void Dispose()
    {
        foreach (var id in Ids)
            try { Unload(id); } catch (Exception ex) { Console.Error.WriteLine(ex); }
    }
}

sealed record LoadedPlugin(PluginContext Context, Plugin Instance, string Directory);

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
