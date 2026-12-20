using System.Security.Cryptography;
using System.Text;
using SLForge.Host.Loader;
using SLForge.InProcess;

namespace SLForge.Host.Packages;

public static class LegacyPackages
{
    internal enum EmbeddedManifestPolicy { Reject, RequireAgreement, Ignore }

    /// <summary>Capture a pinned external-manifest package whose only assembly dependencies are the SDK and framework.</summary>
    public static PluginImageSource CaptureStandalone(string directory, string manifestSha256, string entrySha256, Type pluginContract)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        if (!Path.IsPathFullyQualified(directory)) throw new ArgumentException("Expected an absolute package directory.", nameof(directory));
        string root = Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory));
        byte[] manifestBytes = ReadPinnedLeaf(root, "plugin.json", 64 * 1024, manifestSha256);
        Manifest manifest = Parse(manifestBytes);
        if (manifest.ApiVersion != 1 || !PackageManifest.IsDllName(manifest.EntryAssembly) ||
            manifest.Dependencies is { Length: > 0 } || manifest.SharedAssemblies is { Length: > 0 })
            throw new InvalidDataException("Expected a standalone external manifest with one entry DLL.");

        byte[] image = ReadPinnedLeaf(root, manifest.EntryAssembly, EmbeddedManifestReader.MaxImageBytes, entrySha256);
        return Bind(manifest, image, EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly), pluginContract, EmbeddedManifestPolicy.Reject);
    }

    internal static Manifest Parse(byte[] bytes)
    {
        using var stream = new MemoryStream(bytes, writable: false);
        using var reader = new StreamReader(stream, Encoding.UTF8, detectEncodingFromByteOrderMarks: true);
        return PackageManifest.ParseLegacy(reader.ReadToEnd());
    }

    internal static PluginImageSource Bind(Manifest manifest, byte[] image, IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts,
        Type pluginContract, EmbeddedManifestPolicy policy)
    {
        using var view = new MemoryStream(image, writable: false);
        if (policy != EmbeddedManifestPolicy.Ignore)
        {
            var embedded = EmbeddedManifestReader.Read(view, manifest.EntryAssembly);
            if (embedded is not null && (policy == EmbeddedManifestPolicy.Reject || !PackageManifest.Matches(manifest, embedded)))
                throw new InvalidDataException("Unexpected or conflicting embedded manifest in a legacy package.");
            view.Position = 0;
        }
        var plan = EmbeddedAssemblyPlan.Create(view, new EmbeddedDependencyCatalog(), contracts);
        return PinnedPluginImage.Bind(plan, manifest, pluginContract);
    }

    internal static byte[] ReadPinnedLeaf(string root, string leaf, int limit, string expectedSha256)
    {
        if (expectedSha256 is not { Length: 64 } || !expectedSha256.All(Uri.IsHexDigit))
            throw new ArgumentException("Expected a complete SHA-256 digest.", nameof(expectedSha256));
        byte[] image = EmbeddedScopeSnapshot.ReadStableLeaf(Path.Combine(root, leaf), root, limit);
        if (!StringComparer.OrdinalIgnoreCase.Equals(Convert.ToHexString(SHA256.HashData(image)), expectedSha256))
            throw new InvalidDataException($"Pinned bytes differ for '{leaf}'.");
        return image;
    }
}
