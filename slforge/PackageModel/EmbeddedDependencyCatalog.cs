using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Security.Cryptography;

namespace SLForge.PackageModel;

/// <summary>Full-identity metadata index for an admitted snapshot of the flat Dependencies folder.</summary>
/// <remarks>Does not load code, enumerate Plugins, or consult any default/global load context.</remarks>
internal sealed class EmbeddedDependencyCatalog
{
    internal const int MaxDependencies = 256;
    internal const int MaxCombinedSnapshotBytes = 256 * 1024 * 1024;
    internal const int MaxPublicKeyBytes = 16 * 1024;
    internal sealed record Identity(string Name, Version Version, string Culture, string Token)
    {
        public override string ToString() =>
            $"{Name}, Version={Version}, Culture={(Culture.Length == 0 ? "neutral" : Culture)}, PublicKeyToken={(Token.Length == 0 ? "null" : Token)}";
    }

    internal sealed class Entry
    {
        readonly byte[] image;
        internal Entry(string leaf, Identity identity, byte[] ownedBytes)
        {
            Leaf = leaf;
            Identity = identity;
            image = ownedBytes;
            Digest = Convert.ToHexString(SHA256.HashData(image));
        }
        internal string Leaf { get; }
        internal Identity Identity { get; }
        internal string Digest { get; }
        internal Stream OpenImage() => new MemoryStream(image, writable: false);
    }

    readonly Dictionary<string, List<Entry>> entries = new(StringComparer.OrdinalIgnoreCase);
    readonly Dictionary<string, List<string>> quarantined = new(StringComparer.OrdinalIgnoreCase);
    readonly HashSet<string> leaves = new(StringComparer.OrdinalIgnoreCase);
    int admittedBytes;

    // Caller bounds reading from a direct child; this copy is the one immutable
    // image used for metadata, digest, and the later private ALC load.
    internal void AddSnapshot(string leaf, ReadOnlySpan<byte> image)
    {
        ArgumentNullException.ThrowIfNull(leaf);
        if (!PackageManifest.IsDllName(leaf) || leaf.IndexOf('\0') >= 0)
            throw new InvalidDataException("A dependency snapshot must have a direct DLL filename.");
        if (leaves.Count >= MaxDependencies)
            throw new InvalidDataException("Too many dependency snapshots.");
        if (!leaves.Add(leaf))
        {
            Quarantine(leaf, null);
            throw new InvalidDataException($"Duplicate dependency filename: {leaf}");
        }

        string? declaredName = null;
        try
        {
            if (image.IsEmpty || image.Length > EmbeddedManifestReader.MaxImageBytes ||
                image.Length > MaxCombinedSnapshotBytes - admittedBytes)
                throw new InvalidDataException("Dependency snapshot exceeds the remaining bounded image budget.");
            var ownedBytes = image.ToArray();
            using var stream = new MemoryStream(ownedBytes, writable: false);
            using var pe = new PEReader(stream);
            var cli = pe.PEHeaders.CorHeader;
            if (cli is null || !pe.HasMetadata || cli.MetadataDirectory.RelativeVirtualAddress <= 0 ||
                cli.MetadataDirectory.Size <= 0 ||
                cli.MetadataDirectory.Size > EmbeddedManifestReader.MaxManagedMetadataBytes)
                throw new InvalidDataException("Dependency does not have bounded CLI metadata.");
            var reader = pe.GetMetadataReader(MetadataReaderOptions.None);
            if (!reader.IsAssembly) throw new InvalidDataException("Dependency must be an assembly.");
            var definition = reader.GetAssemblyDefinition();
            declaredName = reader.GetString(definition.Name);
            var name = new AssemblyName
            {
                Name = declaredName,
                Version = definition.Version,
                CultureName = reader.GetString(definition.Culture),
            };
            if (!definition.PublicKey.IsNil)
            {
                var publicKey = reader.GetBlobReader(definition.PublicKey);
                if (publicKey.Length is <= 0 or > MaxPublicKeyBytes ||
                    (definition.Flags & AssemblyFlags.PublicKey) == 0)
                    throw new InvalidDataException("Dependency assembly public-key metadata is invalid.");
                name.SetPublicKey(publicKey.ReadBytes(publicKey.Length));
            }
            else if ((definition.Flags & AssemblyFlags.PublicKey) != 0)
                throw new InvalidDataException("Dependency assembly public key is missing.");
            var identity = MakeIdentity(name);
            if (!entries.TryGetValue(identity.Name, out var variants))
                entries.Add(identity.Name, variants = []);
            variants.Add(new Entry(leaf, identity, ownedBytes));
            admittedBytes += ownedBytes.Length;
        }
        catch (Exception error) when (error is BadImageFormatException or InvalidDataException
                                      or ArgumentException or System.Security.SecurityException)
        {
            Quarantine(leaf, declaredName);
            throw new InvalidDataException($"Dependency provider rejected: {leaf}. {error.Message}", error);
        }
    }

    // Propagate obvious identity from the leaf even when metadata could not be
    // read, and add declared name when it was identified. Never select an alternative
    // for a quarantined name; unrelated valid names remain resolvable.
    internal void Quarantine(string leaf, string? declaredName)
    {
        void Mark(string name)
        {
            if (!quarantined.TryGetValue(name, out var rejected))
                quarantined.Add(name, rejected = []);
            if (!rejected.Contains(leaf, StringComparer.Ordinal))
                rejected.Add(leaf);
        }
        Mark(Path.GetFileNameWithoutExtension(leaf));
        if (!string.IsNullOrWhiteSpace(declaredName)) Mark(declaredName);
    }

    // One compatible version per simple name in this flat catalogue. Even if
    // differently named files carry the same simple name, ambiguity fails closed.
    // Callers must never substitute another plugin or arbitrary default assemblies.
    internal Entry Resolve(AssemblyName requested)
    {
        var demand = MakeIdentity(requested);
        if (quarantined.TryGetValue(demand.Name, out var rejected))
            throw new FileLoadException($"Dependency provider quarantined. Demanded: {demand}. Found: " +
                string.Join(", ", rejected.Order(StringComparer.Ordinal)) + ".");
        if (!entries.TryGetValue(demand.Name, out var found))
            throw new FileNotFoundException($"Dependency missing. Demanded: {demand}. Found: none.");
        if (found.Count != 1 || found[0].Identity != demand)
        {
            var candidates = string.Join("; ", found.OrderBy(e => e.Leaf, StringComparer.Ordinal)
                .Select(e => $"{e.Leaf}: {e.Identity}"));
            throw new FileLoadException($"Dependency identity conflict. Demanded: {demand}. Found: {candidates}.");
        }
        return found[0];
    }

    internal static Identity MakeIdentity(AssemblyName assembly)
    {
        ArgumentNullException.ThrowIfNull(assembly);
        var name = assembly.Name;
        if (string.IsNullOrWhiteSpace(name) || !PackageManifest.IsDllName(name + ".dll")
            || name.Any(c => char.IsControl(c)) || name.Length > 256 || assembly.Version is null)
            throw new InvalidDataException("A fully specified dependency assembly identity is required.");
        var culture = assembly.CultureName;
        if (string.IsNullOrEmpty(culture) || string.Equals(culture, "neutral", StringComparison.OrdinalIgnoreCase))
            culture = "";
        var token = assembly.GetPublicKeyToken() ?? [];
        if (token.Length is not (0 or 8))
            throw new InvalidDataException("Dependency public-key token length is invalid.");
        return new Identity(name.ToUpperInvariant(), assembly.Version, culture.ToUpperInvariant(),
            Convert.ToHexString(token).ToLowerInvariant());
    }
}
