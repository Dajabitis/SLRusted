using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using System.Security.Cryptography;
using SLForge.PackageModel;
using Identity = SLForge.PackageModel.EmbeddedDependencyCatalog.Identity;
using Trusted = SLForge.PackageModel.EmbeddedAssemblyPlan.Trusted;

namespace SLForge.Host.Packages;

/// <summary>Process-lifetime CLR contract identity shared by collectible plugin generations.</summary>
internal sealed class SharedContracts : AssemblyLoadContext
{
    private static readonly ConditionalWeakTable<Assembly, SharedContracts> registries = new();
    private readonly Dictionary<string, Image> approved = new(StringComparer.OrdinalIgnoreCase);
    private readonly IReadOnlyDictionary<string, Trusted> platform;
    private readonly object gate = new();
    private long approvedBytes;

    private SharedContracts(Assembly sdk) : base(isCollectible: false) =>
        platform = EmbeddedAssemblyPlan.ReadTrustedContracts(sdk);

    private sealed record Image(Identity Identity, Identity[] References, byte[] Bytes, string Digest)
    {
        internal Assembly? Loaded { get; set; }
    }

    internal sealed record Pin(string Root, string Path, string Digest);

    internal static IReadOnlyList<Pin> Capture(string directory, IReadOnlyList<string> dependencyRoots, string[] declarations)
    {
        var pins = new List<Pin>();
        int remaining = EmbeddedDependencyCatalog.MaxCombinedSnapshotBytes;
        foreach (string declaration in declarations)
        {
            if (!PackageManifest.IsDllName(declaration)) throw new InvalidDataException("Invalid shared assembly filename.");
            Pin? pin = null;
            foreach (string root in dependencyRoots.Append(directory))
            {
                string path = Path.Combine(root, declaration);
                try { _ = File.GetAttributes(path); }
                catch (FileNotFoundException) { continue; }
                catch (DirectoryNotFoundException) { continue; }
                byte[] bytes = EmbeddedScopeSnapshot.ReadStableLeaf(path, root, remaining);
                remaining -= bytes.Length;
                pin = new(root, path, Digest(bytes));
                break;
            }
            pins.Add(pin ?? throw new InvalidDataException($"Declared shared assembly is missing: {declaration}."));
        }
        return pins;
    }

    internal static IReadOnlyDictionary<string, Trusted> Bind(Assembly sdk,
        IReadOnlyDictionary<string, Trusted> platform, IReadOnlyList<Pin> pins)
    {
        if (pins.Count == 0) return platform;
        var requested = new Image[pins.Count];
        int remaining = EmbeddedDependencyCatalog.MaxCombinedSnapshotBytes;
        for (int i = 0; i < pins.Count; i++)
        {
            var pin = pins[i];
            byte[] bytes = EmbeddedScopeSnapshot.ReadStableLeaf(pin.Path, pin.Root, remaining);
            if (Digest(bytes) != pin.Digest)
                throw new InvalidDataException($"Pinned shared contract changed: {Path.GetFileName(pin.Path)}.");
            remaining -= bytes.Length;
            using var stream = new MemoryStream(bytes, writable: false);
            var (identity, references) = EmbeddedAssemblyPlan.ReadReferences(stream);
            requested[i] = new(identity, references, bytes, pin.Digest);
        }
        return registries.GetValue(sdk, static assembly => new SharedContracts(assembly)).Admit(requested);
    }

    private static string Digest(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes));

    private IReadOnlyDictionary<string, Trusted> Admit(IReadOnlyList<Image> requested)
    {
        lock (gate)
        {
            var declared = new Dictionary<string, Image>(StringComparer.OrdinalIgnoreCase);
            foreach (Image image in requested)
            {
                if (platform.ContainsKey(image.Identity.Name) || !declared.TryAdd(image.Identity.Name, image))
                    throw new InvalidDataException($"Duplicate or reserved shared contract: {image.Identity}.");
                if (approved.TryGetValue(image.Identity.Name, out var existing) &&
                    (existing.Identity != image.Identity || existing.Digest != image.Digest))
                    throw new InvalidDataException($"Conflicting shared contract: {image.Identity}.");
            }
            foreach (Image image in requested)
                foreach (Identity reference in image.References)
                {
                    bool valid = platform.TryGetValue(reference.Name, out var system)
                        ? system.Identity == reference
                        : declared.TryGetValue(reference.Name, out var shared) && shared.Identity == reference;
                    if (!valid) throw new InvalidDataException($"Undeclared or mismatched shared contract reference: {reference}.");
                }

            var fresh = requested.Where(image => !approved.ContainsKey(image.Identity.Name)).ToArray();
            long bytes = fresh.Sum(image => (long)image.Bytes.Length);
            if (approved.Count + fresh.Length > EmbeddedDependencyCatalog.MaxDependencies ||
                approvedBytes + bytes > EmbeddedDependencyCatalog.MaxCombinedSnapshotBytes)
                throw new InvalidDataException("Shared contract registry exceeds its bounded lifetime budget.");
            foreach (Image image in fresh) approved.Add(image.Identity.Name, image);
            approvedBytes += bytes;

            var result = platform.ToDictionary(pair => pair.Key, pair => pair.Value, StringComparer.OrdinalIgnoreCase);
            foreach (Image image in requested)
            {
                Assembly assembly = LoadImage(approved[image.Identity.Name]);
                result.Add(image.Identity.Name, new Trusted(image.Identity, null, assembly));
            }
            return result;
        }
    }

    protected override Assembly? Load(AssemblyName name)
    {
        Identity identity = EmbeddedDependencyCatalog.MakeIdentity(name);
        lock (gate)
        {
            if (platform.TryGetValue(identity.Name, out var system) && system.Identity == identity)
                return system.Loaded ?? Default.LoadFromAssemblyPath(system.Path!);
            if (approved.TryGetValue(identity.Name, out var image) && image.Identity == identity)
                return LoadImage(image);
            throw new FileLoadException($"Shared contract dependency is not admitted: {identity}.");
        }
    }

    private Assembly LoadImage(Image image)
    {
        if (image.Loaded is { } loaded) return loaded;
        using var stream = new MemoryStream(image.Bytes, writable: false);
        return image.Loaded = LoadFromStream(stream);
    }

    protected override IntPtr LoadUnmanagedDll(string name) =>
        throw new DllNotFoundException($"Native shared contract libraries are unsupported: {name}");
}
