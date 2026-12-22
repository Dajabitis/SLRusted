using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using SLForge.Host.Loader;
using SLForge.PackageModel;

namespace SLForge.Host.Packages;

internal sealed record InstallationScope(string Plugins, string Configs, string Data, string? EmbeddedRoot,
    IReadOnlyList<string> Dependencies)
{
    internal static IReadOnlyList<InstallationScope> Read(ReadOnlyMemory<byte> json)
    {
        if (json.Length is 0 or > ManagedPackageBatch.MaxScopeBytes) throw new InvalidDataException("Missing or oversized scope inventory.");
        using JsonDocument document = JsonDocument.Parse(json, new JsonDocumentOptions { MaxDepth = 8 });
        var array = document.RootElement;
        if (array.ValueKind != JsonValueKind.Array || array.GetArrayLength() is < 1 or > 16)
            throw new InvalidDataException("Expected 1 to 16 explicitly configured scopes.");
        var scopes = new List<InstallationScope>();
        var paths = new List<(string Path, bool IsDependency)>();
        foreach (JsonElement row in array.EnumerateArray())
        {
            if (row.ValueKind != JsonValueKind.Object) throw new InvalidDataException("Invalid scope.");
            var keys = new HashSet<string>(StringComparer.Ordinal);
            foreach (var field in row.EnumerateObject())
                if (field.Name is not ("plugins" or "configs" or "data" or "dependencies" or "embeddedRoot") || !keys.Add(field.Name))
                    throw new InvalidDataException($"Unknown or repeated scope field: {field.Name}.");
            string plugins = RequirePath(row, "plugins", paths, false);
            string configs = RequirePath(row, "configs", paths, false);
            string data = RequirePath(row, "data", paths, false);
            if (!row.TryGetProperty("dependencies", out JsonElement deps))
                throw new InvalidDataException("Scope is missing required field 'dependencies'.");
            if (deps.ValueKind != JsonValueKind.Array || deps.GetArrayLength() > 16)
                throw new InvalidDataException("Expected an explicit bounded array of dependency paths.");
            var dependencies = deps.EnumerateArray().Select(dependency => ReadPath(dependency, paths, true)).ToArray();
            string? embedded = row.TryGetProperty("embeddedRoot", out var optIn) ? ReadPath(optIn, paths, false) : null;
            scopes.Add(new(plugins, configs, data, embedded, dependencies));
        }
        return scopes;
    }

    private static string RequirePath(JsonElement row, string name, List<(string Path, bool IsDependency)> others, bool isDependency)
    {
        if (!row.TryGetProperty(name, out JsonElement value))
            throw new InvalidDataException($"Scope is missing required field '{name}'.");
        return ReadPath(value, others, isDependency);
    }

    private static string ReadPath(JsonElement value, List<(string Path, bool IsDependency)> others, bool isDependency)
    {
        if (value.ValueKind != JsonValueKind.String) throw new InvalidDataException("Scope paths must be strings.");
        string? text = value.GetString();
        if (string.IsNullOrWhiteSpace(text) || !Path.IsPathFullyQualified(text) ||
            text.Split(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar).Any(part => part is "." or "..") ||
            OperatingSystem.IsWindows() && (text.Length < 3 || !char.IsAsciiLetter(text[0]) || text[1] != ':'))
            throw new InvalidDataException("Scope paths must be local and absolute, without traversal.");
        string path = Path.TrimEndingDirectorySeparator(Path.GetFullPath(text));
        if (Path.GetDirectoryName(path) is null) throw new InvalidDataException("A filesystem root is not a plugin scope.");
        EmbeddedScopeSnapshot.CheckDirectory(path);
        StringComparison comparison = OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
        foreach (var previous in others)
        {
            if (path.Equals(previous.Path, comparison) && isDependency && previous.IsDependency) return path;
            if (path.Equals(previous.Path, comparison) || path.StartsWith(previous.Path + Path.DirectorySeparatorChar, comparison) ||
                previous.Path.StartsWith(path + Path.DirectorySeparatorChar, comparison))
                throw new InvalidDataException($"Overlapping plugin scope directories: {previous.Path} and {path}.");
        }
        others.Add((path, isDependency));
        return path;
    }

    internal PluginStorage SidecarStorage(string name)
    {
        StringComparison comparison = OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
        if (EmbeddedRoot is not null && name.Equals("embedded", comparison))
            throw new InvalidDataException("This legacy directory name is reserved for embedded plugin storage in this scope.");
        return new PluginStorage(Child(Configs, name), Child(Data, name));
    }

    internal PluginStorage EmbeddedStorage(string id)
    {
        string hash = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(id)));
        return new(Child(Child(Configs, "embedded"), hash), Child(Child(Data, "embedded"), hash));
    }

    private static string Child(string root, string name)
    {
        string path = Path.Combine(root, name);
        try
        {
            var attributes = File.GetAttributes(path);
            if ((attributes & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != FileAttributes.Directory)
                throw new InvalidDataException($"Indirect or non-directory plugin storage: {path}.");
            EmbeddedScopeSnapshot.CheckDirectory(path);
        }
        catch (FileNotFoundException) { }
        catch (DirectoryNotFoundException) { }
        return path;
    }
}
