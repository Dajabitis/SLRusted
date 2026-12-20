using System.Security.Cryptography;
using System.Text;
using SLForge.Host.Loader;
using SLForge.InProcess;

namespace SLForge.Host.Packages;

public static class LegacyPackages
{
    /// <summary>Capture a pinned external-manifest package whose only assembly dependencies are the SDK and framework.</summary>
    public static PluginImageSource CaptureStandalone(string directory, string manifestSha256, string entrySha256, Type pluginContract)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        if (!Path.IsPathFullyQualified(directory)) throw new ArgumentException("Expected an absolute package directory.", nameof(directory));
        string root = Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory));
        byte[] manifestBytes = ReadPinnedLeaf(root, "plugin.json", 64 * 1024, manifestSha256);
        using var manifestStream = new MemoryStream(manifestBytes, writable: false);
        using var reader = new StreamReader(manifestStream, Encoding.UTF8, detectEncodingFromByteOrderMarks: true);
        Manifest manifest = PackageManifest.ParseLegacy(reader.ReadToEnd());
        if (manifest.ApiVersion != 1 || !PackageManifest.IsDllName(manifest.EntryAssembly) ||
            manifest.Dependencies is { Length: > 0 } || manifest.SharedAssemblies is { Length: > 0 })
            throw new InvalidDataException("Expected a standalone external manifest with one entry DLL.");

        byte[] image = ReadPinnedLeaf(root, manifest.EntryAssembly, EmbeddedManifestReader.MaxImageBytes, entrySha256);
        using var view = new MemoryStream(image, writable: false);
        if (EmbeddedManifestReader.Read(view, manifest.EntryAssembly) is not null)
            throw new InvalidDataException("Dual manifests must use mixed-format admission, not the standalone legacy path.");
        view.Position = 0;
        var contracts = EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly);
        var plan = EmbeddedAssemblyPlan.Create(view, new EmbeddedDependencyCatalog(), contracts);
        return PinnedPluginImage.Bind(plan, manifest, pluginContract);
    }

    private static byte[] ReadPinnedLeaf(string root, string leaf, int limit, string expectedSha256)
    {
        if (expectedSha256 is not { Length: 64 } || !expectedSha256.All(Uri.IsHexDigit))
            throw new ArgumentException("Expected a complete SHA-256 digest.", nameof(expectedSha256));
        byte[] image = EmbeddedScopeSnapshot.ReadStableLeaf(Path.Combine(root, leaf), root, limit);
        if (!StringComparer.OrdinalIgnoreCase.Equals(Convert.ToHexString(SHA256.HashData(image)), expectedSha256))
            throw new InvalidDataException($"Pinned bytes differ for '{leaf}'.");
        return image;
    }
}
