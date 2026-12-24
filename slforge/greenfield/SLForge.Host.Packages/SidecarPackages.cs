using System.Security.Cryptography;
using System.Text;
using SLForge.Host.Loader;
using SLForge.PackageModel;

namespace SLForge.Host.Packages;

public static class SidecarPackages
{
    internal const string ManifestLeaf = "plugin.json";
    private const int MaxManifestBytes = 64 * 1024;
    private const int MaxPackageLeaves = 3 * EmbeddedDependencyCatalog.MaxDependencies + 4;

    internal enum EmbeddedManifestPolicy { Reject, RequireAgreement, Ignore }

    /// <summary>Capture a pinned external-manifest package whose only assembly dependencies are the SDK and framework.</summary>
    public static PluginImageSource CaptureStandalone(string directory, string manifestSha256, string entrySha256, Type pluginContract)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        if (!Path.IsPathFullyQualified(directory)) throw new ArgumentException("Expected an absolute package directory.", nameof(directory));
        string root = Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory));
        byte[] manifestBytes = ReadPinnedLeaf(new DirectoryFiles(root), ManifestLeaf, MaxManifestBytes, manifestSha256);
        Manifest manifest = Parse(manifestBytes);
        if (!PackageManifest.IsDllName(manifest.EntryAssembly) ||
            manifest.Dependencies is { Length: > 0 } || manifest.SharedAssemblies is { Length: > 0 })
            throw new InvalidDataException("Expected a standalone external manifest with one entry DLL.");
        if (manifest.ApiVersion != PackageManifest.CurrentApiVersion)
            throw new InvalidDataException(PackageManifest.ApiVersionRefusal(manifest.ApiVersion));

        byte[] image = ReadPinnedLeaf(new DirectoryFiles(root), manifest.EntryAssembly, EmbeddedManifestReader.MaxImageBytes, entrySha256);
        return Bind(manifest, image, EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly), pluginContract, EmbeddedManifestPolicy.Reject);
    }

    internal static byte[] ReadManifest(PackageFiles files) => files.Read(ManifestLeaf, MaxManifestBytes);

    // Keep only the pins until this package is selected for activation.
    internal static Func<PluginImageSource> Pin(Func<PackageFiles> openFiles, Manifest manifest, byte[] manifestBytes,
        IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts, Type pluginContract, EmbeddedManifestPolicy policy,
        IReadOnlyList<string>? dependencyRoots = null)
    {
        string entryLeaf = manifest.EntryAssembly;
        string manifestHash = Digest(manifestBytes);
        PackageFiles captured = openFiles();
        string entryHash = Digest(captured.Read(entryLeaf, EmbeddedManifestReader.MaxImageBytes));
        var shared = SharedContracts.Capture(openFiles, captured, dependencyRoots ?? [], manifest.SharedAssemblies ?? []);
        var privatePins = CapturePrivatePins(captured, manifest);
        return () =>
        {
            PackageFiles files = openFiles();
            ReadPinnedLeaf(files, ManifestLeaf, MaxManifestBytes, manifestHash);
            byte[] image = ReadPinnedLeaf(files, entryLeaf, EmbeddedManifestReader.MaxImageBytes, entryHash);
            var dependencies = new EmbeddedDependencyCatalog();
            foreach (var (leaf, digest) in privatePins)
                dependencies.AddSnapshot(leaf, ReadPinnedLeaf(files, leaf, EmbeddedManifestReader.MaxImageBytes, digest));
            return Bind(manifest, image, SharedContracts.Bind(pluginContract.Assembly, contracts, shared),
                pluginContract, policy, dependencies);
        };
    }

    private static List<(string Leaf, string Digest)> CapturePrivatePins(PackageFiles package, Manifest manifest)
    {
        var names = PackageFiles.NameComparer;
        var files = package.Names().Take(MaxPackageLeaves + 1).Order(StringComparer.Ordinal).ToArray();
        if (files.Length > MaxPackageLeaves) throw new InvalidDataException("Too many sidecar package files.");
        var assemblies = files.Where(PackageManifest.IsDllName).ToHashSet(names);
        var ignored = new HashSet<string>(names) { ManifestLeaf };
        foreach (string assembly in assemblies)
        {
            string stem = Path.GetFileNameWithoutExtension(assembly);
            ignored.Add(stem + ".pdb");
            ignored.Add(stem + ".deps.json");
        }
        var pins = new List<(string Leaf, string Digest)>();
        int remaining = EmbeddedDependencyCatalog.MaxCombinedSnapshotBytes;
        foreach (string leaf in files)
        {
            if (ignored.Contains(leaf) || names.Equals(leaf, manifest.EntryAssembly) ||
                (manifest.SharedAssemblies ?? []).Contains(leaf, names))
                continue;
            if (!assemblies.Contains(leaf))
                throw new InvalidDataException($"Unsupported sidecar package entry '{leaf}'.");
            if (pins.Count >= EmbeddedDependencyCatalog.MaxDependencies || remaining <= 0)
                throw new InvalidDataException("Sidecar private dependency snapshot exceeds its budget.");
            byte[] image = package.Read(leaf, Math.Min(remaining, EmbeddedManifestReader.MaxImageBytes));
            remaining -= image.Length;
            pins.Add((leaf, Digest(image)));
        }
        return pins;
    }

    internal static Manifest Parse(byte[] bytes)
    {
        using var stream = new MemoryStream(bytes, writable: false);
        using var reader = new StreamReader(stream, Encoding.UTF8, detectEncodingFromByteOrderMarks: true);
        return PackageManifest.ParseSidecar(reader.ReadToEnd());
    }

    private static PluginImageSource Bind(Manifest manifest, byte[] image, IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts,
        Type pluginContract, EmbeddedManifestPolicy policy, EmbeddedDependencyCatalog? dependencies = null)
    {
        using var view = new MemoryStream(image, writable: false);
        if (policy != EmbeddedManifestPolicy.Ignore)
        {
            var embedded = EmbeddedManifestReader.Read(view, manifest.EntryAssembly);
            if (embedded is not null && (policy == EmbeddedManifestPolicy.Reject || !PackageManifest.Matches(manifest, embedded)))
                throw new InvalidDataException("Unexpected or conflicting embedded manifest in a sidecar package.");
            view.Position = 0;
        }
        var plan = EmbeddedAssemblyPlan.Create(view, dependencies ?? new EmbeddedDependencyCatalog(), contracts);
        return PinnedPluginImage.Bind(plan, manifest, pluginContract);
    }

    private static string Digest(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes));

    private static byte[] ReadPinnedLeaf(PackageFiles files, string leaf, int limit, string expectedSha256)
    {
        if (expectedSha256 is not { Length: 64 } || !expectedSha256.All(Uri.IsHexDigit))
            throw new ArgumentException("Expected a complete SHA-256 digest.", nameof(expectedSha256));
        byte[] image = files.Read(leaf, limit);
        if (!StringComparer.OrdinalIgnoreCase.Equals(Digest(image), expectedSha256))
            throw new InvalidDataException($"Pinned bytes differ for '{leaf}'.");
        return image;
    }
}
