using System.IO.Compression;
using SLForge.PackageModel;

namespace SLForge.Host.Packages;

/// <summary>The files of one plugin package: a directory, or a ZIP archive that is read in memory and never unpacked.</summary>
internal abstract class PackageFiles
{
    internal static StringComparer NameComparer { get; } =
        OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;

    internal abstract IEnumerable<string> Names();
    internal abstract bool Contains(string leaf);
    internal abstract byte[] Read(string leaf, int limit);
}

internal sealed class DirectoryFiles(string directory) : PackageFiles
{
    internal override IEnumerable<string> Names() =>
        Directory.EnumerateFileSystemEntries(directory).Select(Path.GetFileName).OfType<string>();

    internal override bool Contains(string leaf)
    {
        try { _ = File.GetAttributes(Path.Combine(directory, leaf)); }
        catch (FileNotFoundException) { return false; }
        catch (DirectoryNotFoundException) { return false; }
        return true;
    }

    internal override byte[] Read(string leaf, int limit) =>
        EmbeddedScopeSnapshot.ReadStableLeaf(Path.Combine(directory, leaf), directory, limit);
}

/// <summary>An archive with the package's files at its top, or all of them in one folder, as file managers pack a directory.</summary>
internal sealed class ZipFiles : PackageFiles
{
    internal const string Extension = ".zip";
    private static readonly string[] otherArchives = [".rar", ".7z", ".tar", ".gz", ".tgz", ".xz", ".bz2", ".zst"];

    internal static bool IsOtherArchive(string path) =>
        otherArchives.Contains(Path.GetExtension(path), StringComparer.OrdinalIgnoreCase);

    // What macOS adds to every archive.
    private const string MacFolder = "__MACOSX/";
    private readonly Dictionary<string, ZipArchiveEntry> entries = new(NameComparer);

    internal ZipFiles(string path)
    {
        byte[] bytes = EmbeddedScopeSnapshot.ReadStableLeaf(path, Path.GetDirectoryName(path)!, EmbeddedManifestReader.MaxImageBytes);
        var archive = new ZipArchive(new MemoryStream(bytes, writable: false), ZipArchiveMode.Read);
        var files = archive.Entries.Select(entry => (Name: entry.FullName.Replace('\\', '/'), Entry: entry))
            .Where(file => !file.Name.EndsWith('/') && !file.Name.StartsWith(MacFolder, StringComparison.Ordinal)).ToArray();
        string folder = files.Length == 0 ? "" : files[0].Name[..(files[0].Name.IndexOf('/') + 1)];
        if (!files.All(file => file.Name.StartsWith(folder, StringComparison.Ordinal))) folder = "";
        foreach (var (name, entry) in files)
        {
            string leaf = name[folder.Length..];
            if (leaf.IndexOfAny(['/', ':']) >= 0)
                throw new InvalidDataException($"A plugin archive cannot have subfolders: '{name}'.");
            if (!entries.TryAdd(leaf, entry))
                throw new InvalidDataException($"The plugin archive has '{leaf}' twice.");
        }
    }

    internal override IEnumerable<string> Names() => entries.Keys;

    internal override bool Contains(string leaf) => entries.ContainsKey(leaf);

    internal override byte[] Read(string leaf, int limit)
    {
        if (!entries.TryGetValue(leaf, out var entry))
            throw new InvalidDataException($"The plugin archive has no '{leaf}'.");
        limit = Math.Min(limit, EmbeddedManifestReader.MaxImageBytes);
        using var source = entry.Open();
        using var image = new MemoryStream();
        // The size an archive claims is not proof of what it unpacks to.
        var block = new byte[81920];
        for (int read; (read = source.Read(block)) > 0;)
        {
            if (image.Length + read > limit) throw new InvalidDataException($"'{leaf}' in the plugin archive is too large.");
            image.Write(block, 0, read);
        }
        if (image.Length == 0) throw new InvalidDataException($"'{leaf}' in the plugin archive is empty.");
        return image.ToArray();
    }
}
