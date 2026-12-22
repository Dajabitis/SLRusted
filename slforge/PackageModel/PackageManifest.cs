using System.Text.Json;

namespace SLForge.PackageModel;

internal sealed record Manifest(string Id, string EntryAssembly, string EntryType, int ApiVersion,
    string[]? Dependencies, string[]? SharedAssemblies);

internal static class PackageManifest
{
    internal const int CurrentApiVersion = 2;

    internal static string ApiVersionRefusal(int version) =>
        $"Unsupported plugin API version {version}; this Host requires API version {CurrentApiVersion}. Recompile the plugin against the current SLForge SDK.";

    private static readonly JsonSerializerOptions LegacyJson = new() { PropertyNameCaseInsensitive = true };

    internal static bool Matches(Manifest left, Manifest right) =>
        left.Id == right.Id && left.EntryAssembly == right.EntryAssembly && left.EntryType == right.EntryType &&
        left.ApiVersion == right.ApiVersion && (left.Dependencies ?? []).SequenceEqual(right.Dependencies ?? [], StringComparer.Ordinal) &&
        (left.SharedAssemblies ?? []).SequenceEqual(right.SharedAssemblies ?? [], StringComparer.Ordinal);

    private static readonly HashSet<string> LegacyFields = new(StringComparer.OrdinalIgnoreCase)
    {
        nameof(Manifest.Id), nameof(Manifest.EntryAssembly), nameof(Manifest.EntryType),
        nameof(Manifest.ApiVersion), nameof(Manifest.Dependencies), nameof(Manifest.SharedAssemblies)
    };

    internal static Manifest ParseSidecar(string json)
    {
        using var document = JsonDocument.Parse(json);
        JsonElement root = document.RootElement;
        if (root.ValueKind == JsonValueKind.Object)
        {
            var fields = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (JsonProperty field in root.EnumerateObject())
                if (LegacyFields.Contains(field.Name) && !fields.Add(field.Name))
                    throw new InvalidDataException("Duplicate sidecar manifest field.");
        }
        return Validate(root.Deserialize<Manifest>(LegacyJson));
    }

    internal static bool IsDllName(string file) =>
        file.IndexOfAny(['/', '\\', ':']) < 0 && file.EndsWith(".dll", StringComparison.OrdinalIgnoreCase);

    // Mirrors slforge_inprocess::resources::is_valid_plugin_id: one short UTF-8 token.
    private static bool IsValidId(string? id)
    {
        if (string.IsNullOrEmpty(id) || id is "." or "..") return false;
        if (System.Text.Encoding.UTF8.GetByteCount(id) > 128) return false;
        foreach (var character in id)
        {
            if (char.IsWhiteSpace(character) || char.IsControl(character) || character is '/' or '\\') return false;
        }
        return true;
    }

    // Shared field semantics; format-specific PE and JSON checks stay in the reader.
    internal static Manifest Validate(Manifest? manifest)
    {
        if (manifest is null) throw new InvalidDataException("Empty manifest");
        if (!IsValidId(manifest.Id) || string.IsNullOrWhiteSpace(manifest.EntryAssembly) || string.IsNullOrWhiteSpace(manifest.EntryType))
            throw new InvalidDataException("Invalid manifest");
        var dependencies = manifest.Dependencies ?? [];
        if (dependencies.Any(d => !IsValidId(d)) ||
            dependencies.Distinct(StringComparer.Ordinal).Count() != dependencies.Length)
            throw new InvalidDataException($"Invalid or duplicate dependencies in plugin {manifest.Id}");
        var shared = manifest.SharedAssemblies ?? [];
        if (shared.Any(f => f is null || !IsDllName(f)) ||
            shared.Distinct(StringComparer.OrdinalIgnoreCase).Count() != shared.Length)
            throw new InvalidDataException($"Invalid or duplicate sharedAssemblies in plugin {manifest.Id}");
        if (manifest.ApiVersion != CurrentApiVersion)
            throw new InvalidDataException(ApiVersionRefusal(manifest.ApiVersion));
        return manifest;
    }
}
