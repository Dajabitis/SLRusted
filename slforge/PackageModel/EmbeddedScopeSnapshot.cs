using System.Security.Cryptography;

namespace SLForge.PackageModel;

/// <summary>Stable owned images for new flat managed Plugins/ and Dependencies/ folders.</summary>
internal sealed class EmbeddedScopeSnapshot
{
    internal const int MaxPluginEntries = 128;
    internal const int MaxEntryBytes = 256 * 1024 * 1024;
    internal sealed record Refusal(string Path, string Reason)
    {
        internal string? ValidatedPluginId { get; init; }
    }

    internal sealed class Entry
    {
        readonly byte[] image;
        internal Entry(string origin, Manifest manifest, byte[] ownedBytes)
        {
            Origin = origin;
            Manifest = manifest;
            image = ownedBytes;
            Digest = Convert.ToHexString(SHA256.HashData(image));
        }
        internal string Origin { get; }
        internal Manifest Manifest { get; }
        internal string Digest { get; }
        internal Stream OpenImage() => new MemoryStream(image, writable: false);
    }

    internal sealed record CaptureResult(IReadOnlyList<Entry> Plugins,
        EmbeddedDependencyCatalog Dependencies, IReadOnlyList<Refusal> Rejected);

    // Explicit caller supplies the authorized scope, not a path read from a manifest.
    // Legacy package directories under Plugins are not inspected by this scanner.
    internal static CaptureResult Capture(string scope)
    {
        if (string.IsNullOrWhiteSpace(scope) || !Path.IsPathFullyQualified(scope))
            throw new InvalidDataException("EmbeddedRoot must be an explicit absolute, authorized scope.");
        scope = Path.TrimEndingDirectorySeparator(Path.GetFullPath(scope));
        CheckDirectory(scope);
        var plugins = Path.Combine(scope, "Plugins");
        var dependencyRoot = Path.Combine(scope, "Dependencies");
        var dependencies = new EmbeddedDependencyCatalog();
        var result = new List<Entry>();
        var rejected = new List<Refusal>();

        int dependencyBytes = EmbeddedDependencyCatalog.MaxCombinedSnapshotBytes;
        foreach (var path in Scan(dependencyRoot, EmbeddedDependencyCatalog.MaxDependencies))
        {
            try
            {
                var image = ReadStableLeaf(path, dependencyRoot, dependencyBytes);
                dependencies.AddSnapshot(Path.GetFileName(path), image);
                dependencyBytes -= image.Length;
            }
            catch (Exception error) when (error is InvalidDataException or IOException
                                          or UnauthorizedAccessException or ArgumentException)
            {
                dependencies.Quarantine(Path.GetFileName(path), null);
                rejected.Add(new Refusal(path,error.Message));
            }
        }

        int pluginBytes = MaxEntryBytes;
        foreach (var path in Scan(plugins, MaxPluginEntries))
        {
            string? validatedPluginId = null;
            try
            {
                var image = ReadStableLeaf(path, plugins, pluginBytes);
                using var pe = new MemoryStream(image, writable: false);
                var manifest = EmbeddedManifestReader.Read(pe, Path.GetFileName(path));
                if (manifest is null)
                    continue; // absent: not a discoverable flat package.
                validatedPluginId = manifest.Id;
                if (manifest.SharedAssemblies is { Length: > 0 })
                    throw new InvalidDataException("A flat embedded plugin cannot declare shared assemblies.");
                result.Add(new Entry(path, manifest, image));
                pluginBytes -= image.Length;
            }
            catch (Exception error) when (error is InvalidDataException or IOException
                                          or UnauthorizedAccessException or ArgumentException)
            {
                rejected.Add(new Refusal(path,error.Message) { ValidatedPluginId = validatedPluginId });
            }
        }
        return new CaptureResult(result, dependencies, rejected);
    }

    // An entry replaced after discovery is not admitted on a stale decision.
    // Even if replacement races this recheck, the isolated loader still only
    // receives the previously verified staged bytes, never a pathname to reopen.
    internal static void VerifyUnchangedEntry(string authorizedScope, Entry entry)
    {
        if (string.IsNullOrWhiteSpace(authorizedScope) || !Path.IsPathFullyQualified(authorizedScope))
            throw new InvalidDataException("EmbeddedRoot must be an explicit absolute, authorized scope.");
        var root = Path.Combine(Path.TrimEndingDirectorySeparator(Path.GetFullPath(authorizedScope)), "Plugins");
        var current = ReadStableLeaf(entry.Origin,root,EmbeddedManifestReader.MaxImageBytes);
        if (!StringComparer.Ordinal.Equals(Convert.ToHexString(SHA256.HashData(current)),entry.Digest))
            throw new InvalidDataException("Embedded entry was replaced after discovery; rescan before activation.");
    }

    static string[] Scan(string root, int limit)
    {
        // Missing optional Dependencies permits self-contained entry DLLs.
        // An existing directory entry with that name must be ordinary.
        if (!Directory.Exists(root))
        {
            if (File.Exists(root))
                throw new InvalidDataException($"Embedded scope path is not a directory: {root}");
            return [];
        }
        CheckDirectory(root);
        var paths = Directory.EnumerateFiles(root, "*", SearchOption.TopDirectoryOnly)
            .Where(p => Path.GetExtension(p).Equals(".dll", StringComparison.OrdinalIgnoreCase))
            .Take(limit + 1).ToArray();
        if (paths.Length > limit)
            throw new InvalidDataException($"Too many DLL entries in embedded scope: {root}");
        return paths.Order(StringComparer.Ordinal).ToArray();
    }

    internal static void CheckDirectory(string directory)
    {
        for (DirectoryInfo? path = new(directory); path is not null; path = path.Parent)
            if (!path.Exists || (path.Attributes & FileAttributes.ReparsePoint) != 0)
                throw new InvalidDataException($"Embedded scope directory is missing or indirect: {path.FullName}");
    }

    internal static byte[] ReadStableLeaf(string path, string root, int remainingBytes)
    {
        path = Path.GetFullPath(path);
        var comparer = OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
        if (!comparer.Equals(Path.GetDirectoryName(path),root))
            throw new InvalidDataException("An embedded scope DLL must be a direct child.");
        CheckDirectory(root);
        var before = new FileInfo(path);
        if (!before.Exists || (before.Attributes & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0 ||
            before.Length <= 0 || before.Length > EmbeddedManifestReader.MaxImageBytes || before.Length > remainingBytes)
            throw new InvalidDataException("Embedded scope DLL is indirect, missing or outside the image budget.");
        var length = before.Length;
        var modified = before.LastWriteTimeUtc;
        using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        if (stream.Length != length)
            throw new InvalidDataException("Embedded scope DLL length changed at open.");
        var image = new byte[checked((int)length)];
        stream.ReadExactly(image);
        if (stream.ReadByte() != -1) throw new InvalidDataException("Embedded scope DLL grew during capture.");
        stream.Position = 0;
        // A second read through the same held handle is bounded to the same image;
        // a replaced pathname can never substitute bytes into this stored image.
        Span<byte> block = stackalloc byte[8192];
        for (int offset = 0; offset < image.Length;)
        {
            int amount = Math.Min(block.Length, image.Length - offset);
            stream.ReadExactly(block[..amount]);
            if (!block[..amount].SequenceEqual(image.AsSpan(offset,amount)))
                throw new InvalidDataException("Embedded scope DLL bytes changed during capture.");
            offset += amount;
        }
        var after = new FileInfo(path);
        if (stream.ReadByte() != -1 || !after.Exists || after.Length != length ||
            after.LastWriteTimeUtc != modified || (after.Attributes & FileAttributes.ReparsePoint) != 0)
            throw new InvalidDataException("Embedded scope DLL path or size changed during capture.");
        return image;
    }
}
