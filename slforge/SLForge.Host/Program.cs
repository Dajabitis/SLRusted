using System.Reflection;
using System.Runtime.Loader;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Security.Cryptography;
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
            "serviceExchange" => manager.ServiceExchange(root),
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

sealed record Manifest(string Id, string EntryAssembly, string EntryType, int ApiVersion,
    string[]? Dependencies, string[]? SharedAssemblies);

sealed class PluginManager : IDisposable
{
    readonly Dictionary<string, LoadedPlugin> plugins = new(StringComparer.Ordinal);
    readonly ServiceRuntime services = new();
    readonly Dictionary<string, (Assembly Assembly, string Hash)> sharedAssemblies = new(StringComparer.OrdinalIgnoreCase);
    ulong nextGeneration;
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
        var dependencies = manifest.Dependencies ?? Array.Empty<string>();
        foreach (var dependency in dependencies)
            if (!plugins.ContainsKey(dependency)) throw new InvalidDataException($"Missing plugin dependency: {dependency}");
        if (Path.GetFileName(manifest.EntryAssembly) != manifest.EntryAssembly)
            throw new InvalidDataException("Entry assembly must be a file name");
        var assemblyPath = Path.Combine(dir, manifest.EntryAssembly);
        var shared = LoadShared(dir, manifest.SharedAssemblies ?? Array.Empty<string>());
        var context = new PluginContext(assemblyPath, shared);
        Plugin? instance = null;
        ServiceRuntime.Context? moduleContext = null;
        try
        {
            var assembly = context.LoadFromAssemblyPath(assemblyPath);
            var type = assembly.GetType(manifest.EntryType, throwOnError: true)!;
            if (Activator.CreateInstance(type) is not Plugin plugin) throw new InvalidDataException("Entry type is not an SDK plugin");
            instance = plugin;
            moduleContext = services.Create(manifest.Id, checked(++nextGeneration), plugin is SLForgeModule);
            plugin.Context = moduleContext;
            moduleContext.Registering = plugin is SLForgeModule;
            try { plugin.OnEnabled(); }
            finally { moduleContext.Registering = false; }
            plugins.Add(manifest.Id, new LoadedPlugin(context, plugin, dir, moduleContext, dependencies));
            return new { ok = true, id = manifest.Id };
        }
        catch
        {
            if (instance is not null) { try { instance.OnDisabled(); } catch (Exception ex) { Console.Error.WriteLine(ex); } }
            if (moduleContext is not null) services.Remove(moduleContext);
            context.Unload();
            throw;
        }
    }

    public object Unload(string id)
    {
        var dependent = plugins.FirstOrDefault(p => p.Key != id && p.Value.Dependencies.Contains(id, StringComparer.Ordinal)).Key;
        if (dependent is not null) throw new InvalidOperationException($"Plugin {dependent} depends on {id}");
        if (!plugins.Remove(id, out var plugin)) throw new KeyNotFoundException("Plugin is not loaded");
        try { plugin.Instance.OnDisabled(); }
        finally { services.Remove(plugin.Services); plugin.Context.Unload(); }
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

    public object ServiceExchange(JsonElement root)
    {
        services.Complete(root.GetProperty("results"));
        services.Publish(root.GetProperty("events"));
        return new { ok = true, calls = services.DrainCalls() };
    }

    Dictionary<string, Assembly> LoadShared(string directory, string[] files)
    {
        var result = new Dictionary<string, Assembly>(StringComparer.OrdinalIgnoreCase);
        foreach (var file in files)
        {
            if (Path.GetFileName(file) != file || !file.EndsWith(".dll", StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException("Shared assemblies must be DLL file names");
            var path = Path.GetFullPath(Path.Combine(directory, file));
            var name = AssemblyName.GetAssemblyName(path);
            if (name.Name is null || name.Name == typeof(Plugin).Assembly.GetName().Name)
                throw new InvalidDataException("Invalid shared assembly identity");
            var hash = Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path)));
            if (!sharedAssemblies.TryGetValue(name.Name, out var shared))
            {
                shared = (AssemblyLoadContext.Default.LoadFromAssemblyPath(path), hash);
                sharedAssemblies.Add(name.Name, shared);
            }
            if (shared.Hash != hash || !StringComparer.OrdinalIgnoreCase.Equals(shared.Assembly.GetName().FullName, name.FullName))
                throw new InvalidDataException($"Conflicting shared assembly: {name.FullName}");
            result.Add(name.Name, shared.Assembly);
        }
        return result;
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
        // Reverse dependency order: never disable a provider while a consumer is still active.
        while (plugins.Count > 0)
        {
            var id = Ids.FirstOrDefault(candidate => !plugins.Any(p => p.Key != candidate && p.Value.Dependencies.Contains(candidate, StringComparer.Ordinal)));
            if (id is null) { Console.Error.WriteLine("Cyclic plugin dependencies prevent shutdown"); break; }
            try { Unload(id); } catch (Exception ex) { Console.Error.WriteLine(ex); }
        }
    }
}

sealed record LoadedPlugin(PluginContext Context, Plugin Instance, string Directory, ServiceRuntime.Context Services, string[] Dependencies);

sealed class PluginContext : AssemblyLoadContext
{
    readonly AssemblyDependencyResolver resolver;
    readonly string directory;
    readonly Dictionary<string, Assembly> shared;
    public PluginContext(string assembly, Dictionary<string, Assembly> shared) : base(isCollectible: true)
    {
        this.shared = shared;
        resolver = new AssemblyDependencyResolver(assembly);
        directory = Path.GetDirectoryName(assembly)!;
    }
    protected override Assembly? Load(AssemblyName name)
    {
        if (name.Name == typeof(Plugin).Assembly.GetName().Name) return typeof(Plugin).Assembly;
        if (name.Name is not null && shared.TryGetValue(name.Name, out var contract))
        {
            if (!StringComparer.OrdinalIgnoreCase.Equals(name.FullName, contract.GetName().FullName))
                throw new FileLoadException($"Shared contract identity mismatch: {name.FullName}");
            return contract;
        }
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
