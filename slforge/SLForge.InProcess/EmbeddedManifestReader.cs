using System.Text.Json;
using SLForge.ManifestFormat;

namespace SLForge.InProcess;

internal static class EmbeddedManifestReader
{
    internal const int MaxImageBytes = BoundedManifestResource.MaxImageBytes;
    internal const int MaxManagedMetadataBytes = BoundedManifestResource.MaxManagedMetadataBytes;
    static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNameCaseInsensitive = true,
        MaxDepth = 8,
    };

    // Caller owns path admission, stable bytes and preactivation shadow revalidation.
    internal static Manifest? Read(Stream image, string entryDllLeaf)
    {
        ArgumentException.ThrowIfNullOrEmpty(entryDllLeaf);
        if (!PluginManager.IsDllName(entryDllLeaf))
            throw new InvalidDataException("Embedded manifest entry must be a DLL leaf.");
        var bytes = BoundedManifestResource.Read(image);
        if (bytes is null) return null;
        try { return Parse(bytes, entryDllLeaf); }
        catch (JsonException error)
        {
            throw new InvalidDataException("Invalid embedded manifest JSON.", error);
        }
    }

    static Manifest Parse(byte[] bytes, string entryDllLeaf)
    {
        using var document = JsonDocument.Parse(bytes.AsMemory(), new JsonDocumentOptions { MaxDepth = 8 });
        if (document.RootElement.ValueKind != JsonValueKind.Object)
            throw new InvalidDataException("Embedded manifest JSON must be an object.");

        // Do not admit last-property-wins spelling variants under case-insensitive deserialization.
        var keys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var field in document.RootElement.EnumerateObject())
            if (!keys.Add(field.Name))
                throw new InvalidDataException("Duplicate embedded manifest field.");

        var manifest = PluginManager.ValidateManifest(document.RootElement.Deserialize<Manifest>(JsonOptions));
        if (manifest.ApiVersion != 1)
            throw new InvalidDataException("Unsupported embedded manifest API version.");
        if (!StringComparer.Ordinal.Equals(manifest.EntryAssembly, entryDllLeaf))
            throw new InvalidDataException("Embedded manifest must name its own entry DLL leaf.");
        return manifest;
    }
}
