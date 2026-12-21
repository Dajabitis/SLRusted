using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Runtime.InteropServices;
using System.Runtime.Loader;

namespace SLForge.PackageModel;

/// <summary>Preflight a closed, exact private assembly graph before loading plugin code.</summary>
internal sealed class EmbeddedAssemblyPlan
{
    const int MaxStaticReferences = 4096;
    internal sealed record Trusted(EmbeddedDependencyCatalog.Identity Identity, string? Path, Assembly? Loaded);
    sealed record Binding(EmbeddedDependencyCatalog.Identity Identity, Trusted? Trusted,
        EmbeddedDependencyCatalog.Entry? Private);

    readonly byte[] entry;
    readonly Dictionary<string, Binding> bindings;

    EmbeddedAssemblyPlan(byte[] entry, Dictionary<string, Binding> bindings)
    {
        this.entry = entry;
        this.bindings = bindings;
    }

    // The scope admits only the runtime's actual platform directory, not arbitrary
    // app paths carried by the process-wide TPA list. No Assembly.Load is used here.
    internal static IReadOnlyDictionary<string, Trusted> ReadTrustedContracts(Assembly sdk)
    {
        var tpa = AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES") as string
            ?? throw new InvalidOperationException("No trusted platform assembly list.");
        return ReadTrustedContracts(RuntimeEnvironment.GetRuntimeDirectory(), tpa, sdk);
    }

    // Shared implementation used by the Host and its isolated regression fixture.
    internal static IReadOnlyDictionary<string, Trusted> ReadTrustedContracts(
        string runtimeDirectory, string tpa, Assembly sdk)
    {
        var framework = Path.TrimEndingDirectorySeparator(Path.GetFullPath(runtimeDirectory));
        var pathComparer = OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
        var trusted = new Dictionary<string, Trusted>(StringComparer.OrdinalIgnoreCase);
        // The real Host SDK may reside in the Host component load context, not Default.
        var sdkIdentity = EmbeddedDependencyCatalog.MakeIdentity(sdk.GetName());
        trusted.Add(sdkIdentity.Name, new Trusted(sdkIdentity, null, sdk));
        var seenFrameworkPaths = new HashSet<string>(pathComparer);
        foreach (var item in tpa.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries)
                     .Order(StringComparer.Ordinal))
        {
            var path = Path.GetFullPath(item);
            if (!pathComparer.Equals(Path.GetDirectoryName(path), framework))
                continue;
            // A repeated normalized framework path is not a second candidate.
            if (!seenFrameworkPaths.Add(path))
                continue;
            var identity = EmbeddedDependencyCatalog.MakeIdentity(AssemblyName.GetAssemblyName(path));
            if (!trusted.TryAdd(identity.Name, new Trusted(identity, path, null)))
                throw new InvalidDataException($"Ambiguous trusted platform identity: {identity.Name}.");
        }
        return trusted;
    }

    internal static EmbeddedAssemblyPlan Create(Stream stableEntry, EmbeddedDependencyCatalog dependencies,
        IReadOnlyDictionary<string, Trusted> trusted)
    {
        using var entryView = stableEntry;
        if (!entryView.CanRead || !entryView.CanSeek || entryView.Position != 0 ||
            entryView.Length <= 0 || entryView.Length > EmbeddedManifestReader.MaxImageBytes)
            throw new InvalidDataException("Entry assembly is outside the bounded snapshot.");
        var entry = new byte[checked((int)entryView.Length)];
        entryView.ReadExactly(entry);
        if (entryView.ReadByte() != -1)
            throw new InvalidDataException("Entry snapshot length changed.");
        using var entryImage = new MemoryStream(entry, writable: false);
        var (entryIdentity, first) = ReadReferences(entryImage);
        if (trusted.ContainsKey(entryIdentity.Name))
            throw new FileLoadException($"Plugin entry collides with reserved framework/SDK identity: {entryIdentity}.");
        var bindings = new Dictionary<string, Binding>(StringComparer.OrdinalIgnoreCase);
        var queue = new Queue<EmbeddedDependencyCatalog.Identity>(first);
        int examined = 0;
        while (queue.TryDequeue(out var demand))
        {
            if (++examined > MaxStaticReferences)
                throw new InvalidDataException("Plugin dependency graph exceeds the reference limit.");
            if (StringComparer.OrdinalIgnoreCase.Equals(demand.Name, entryIdentity.Name))
            {
                if (demand != entryIdentity)
                    throw new FileLoadException($"Entry identity conflict. Demanded: {demand}. Found: {entryIdentity}.");
                continue;
            }
            if (bindings.TryGetValue(demand.Name, out var existing))
            {
                if (existing.Identity != demand)
                    throw new FileLoadException($"Incompatible references in one ALC. Demanded: {demand}. Found: {existing.Identity}.");
                continue;
            }
            if (trusted.TryGetValue(demand.Name, out var reserved))
            {
                if (reserved.Identity != demand)
                    throw new FileLoadException($"Trusted contract mismatch. Demanded: {demand}. Found: {reserved.Identity}.");
                bindings.Add(demand.Name, new Binding(demand, reserved, null));
                continue;
            }

            // Resolve exact snapshot; never select a provider by proximity or highest version.
            var resolved = dependencies.Resolve(ToAssemblyName(demand));
            using var image = resolved.OpenImage();
            var (identity, references) = ReadReferences(image);
            if (identity != demand)
                throw new FileLoadException($"Private snapshot mismatch. Demanded: {demand}. Found: {identity}.");
            bindings.Add(demand.Name, new Binding(demand, null, resolved));
            foreach (var next in references)
                queue.Enqueue(next);
            if (queue.Count > MaxStaticReferences)
                throw new InvalidDataException("Plugin dependency graph exceeds the queued reference limit.");
        }
        return new EmbeddedAssemblyPlan(entry, bindings);
    }

    internal AssemblyLoadContext CreateContext() => new StrictContext(entry, bindings);

    internal Assembly LoadEntry(AssemblyLoadContext context)
    {
        if (context is not StrictContext strict || !strict.HasImage(entry))
            throw new InvalidOperationException("Context does not belong to this package snapshot.");
        return strict.LoadEntry();
    }

    internal (AssemblyLoadContext Context, Assembly Entry) Instantiate()
    {
        var context = CreateContext();
        try { return (context, LoadEntry(context)); }
        catch { context.Unload(); throw; }
    }

    static AssemblyName ToAssemblyName(EmbeddedDependencyCatalog.Identity identity)
    {
        var result = new AssemblyName { Name = identity.Name, Version = identity.Version,
            CultureName = identity.Culture.Length == 0 ? null : identity.Culture };
        if (identity.Token.Length != 0) result.SetPublicKeyToken(Convert.FromHexString(identity.Token));
        return result;
    }

    internal static (EmbeddedDependencyCatalog.Identity, EmbeddedDependencyCatalog.Identity[]) ReadReferences(Stream image)
    {
        using var pe = new PEReader(image, PEStreamOptions.LeaveOpen);
        var cli = pe.PEHeaders.CorHeader;
        if (cli is null || !pe.HasMetadata || cli.MetadataDirectory.RelativeVirtualAddress <= 0 ||
            cli.MetadataDirectory.Size is <= 0 or > EmbeddedManifestReader.MaxManagedMetadataBytes)
            throw new InvalidDataException("Plugin graph image has missing or unbounded CLI metadata.");
        var reader = pe.GetMetadataReader(MetadataReaderOptions.None);
        if (!reader.IsAssembly || reader.AssemblyReferences.Count > MaxStaticReferences)
            throw new InvalidDataException("Plugin graph image has invalid assembly or reference count.");
        AssemblyName Identity(StringHandle name, Version version, StringHandle culture, BlobHandle key,
            AssemblyFlags flags, bool definition)
        {
            var identity = new AssemblyName { Name = reader.GetString(name), Version = version,
                CultureName = culture.IsNil ? null : reader.GetString(culture) };
            if (key.IsNil)
            {
                if ((flags & AssemblyFlags.PublicKey) != 0)
                    throw new InvalidDataException("Assembly identity public key is missing.");
                return identity;
            }
            var blob = reader.GetBlobReader(key);
            if ((flags & AssemblyFlags.PublicKey) != 0)
            {
                if (blob.Length is <= 0 or > EmbeddedDependencyCatalog.MaxPublicKeyBytes)
                    throw new InvalidDataException("Assembly identity public key is invalid.");
                identity.SetPublicKey(blob.ReadBytes(blob.Length));
            }
            else
            {
                if (definition || blob.Length != 8)
                    throw new InvalidDataException("Assembly reference token must be exactly eight bytes.");
                identity.SetPublicKeyToken(blob.ReadBytes(blob.Length));
            }
            return identity;
        }

        var def = reader.GetAssemblyDefinition();
        var own = EmbeddedDependencyCatalog.MakeIdentity(
            Identity(def.Name, def.Version, def.Culture, def.PublicKey, def.Flags, true));
        var references = reader.AssemblyReferences.Select(handle =>
        {
            var reference = reader.GetAssemblyReference(handle);
            return EmbeddedDependencyCatalog.MakeIdentity(
                Identity(reference.Name, reference.Version, reference.Culture,
                    reference.PublicKeyOrToken, reference.Flags, false));
        }).ToArray();
        return (own, references);
    }

    // LoadFromStream consumes exactly the admitted bytes. This is isolation for
    // dependency/lifetime binding, not a sandbox against deliberate plugin APIs.
    sealed class StrictContext(byte[] image, Dictionary<string, Binding> bindings)
        : AssemblyLoadContext(isCollectible: true)
    {
        internal bool HasImage(byte[] expected) => ReferenceEquals(image, expected);

        internal Assembly LoadEntry()
        {
            using var entryImage = new MemoryStream(image, writable: false);
            return LoadFromStream(entryImage);
        }

        protected override Assembly? Load(AssemblyName name)
        {
            var demand = EmbeddedDependencyCatalog.MakeIdentity(name);
            if (!bindings.TryGetValue(demand.Name, out var binding) || binding.Identity != demand)
                throw new FileLoadException($"Assembly is not in the exact admitted private closure: {demand}.");
            if (binding.Trusted is { } reserved)
            {
                var loaded = reserved.Loaded ?? Default.LoadFromAssemblyPath(reserved.Path!);
                if (EmbeddedDependencyCatalog.MakeIdentity(loaded.GetName()) != reserved.Identity)
                    throw new FileLoadException($"Resolved trusted contract differs from demand: {demand}.");
                if (reserved.Path is { } path && !string.Equals(
                        Path.GetFullPath(loaded.Location), path,
                        OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal))
                    throw new FileLoadException($"Resolved trusted contract does not originate from its admitted path: {demand}.");
                return loaded;
            }
            using var admitted = binding.Private!.OpenImage();
            var assembly = LoadFromStream(admitted);
            if (EmbeddedDependencyCatalog.MakeIdentity(assembly.GetName()) != demand)
                throw new FileLoadException($"Loaded private identity differs from demand: {demand}.");
            return assembly;
        }

        protected override IntPtr LoadUnmanagedDll(string name) =>
            throw new DllNotFoundException($"Native library resolution is not supported by the embedded plugin layout: {name}");
    }
}
