using Microsoft.Build.Framework;
using System.Text;
using System.Text.Json;
using SLForge.ManifestFormat;

namespace SLForge.ManifestTool;

public abstract class EmbeddedManifestTask : Microsoft.Build.Utilities.Task
{
    [Required] public string ProjectFile { get; set; } = "";
    public string PluginId { get; set; } = "";
    public string EntryType { get; set; } = "";
    [Required] public string TargetFileName { get; set; } = "";
    public ITaskItem[] Dependencies { get; set; } = [];
    public bool Enabled { get; set; }

    protected string ProjectDirectory => Path.GetDirectoryName(Path.GetFullPath(ProjectFile))!;

    protected byte[]? RequestedBytes()
    {
        if (!Enabled) return null;
        static bool ValidId(string id) =>
            !string.IsNullOrEmpty(id) && id is not ("." or "..") && Encoding.UTF8.GetByteCount(id) <= 128 &&
            !id.Any(c => char.IsWhiteSpace(c) || char.IsControl(c) || c is '/' or '\\');

        if (File.Exists(Path.Combine(ProjectDirectory, "plugin.json")))
            throw new InvalidDataException("Embedded mode uses project metadata, not manual plugin.json.");
        if (!ValidId(PluginId))
            throw new InvalidDataException("An explicit valid SLForgePluginId is required.");
        if (string.IsNullOrWhiteSpace(EntryType) || EntryType.Length > 1024 ||
            EntryType.Any(char.IsWhiteSpace) || EntryType.Any(char.IsControl))
            throw new InvalidDataException("An explicit exact SLForgePluginEntryType is required.");
        if (string.IsNullOrWhiteSpace(TargetFileName) ||
            TargetFileName.IndexOfAny(['/', '\\', ':', '\0']) >= 0 ||
            !TargetFileName.EndsWith(".dll", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("TargetFileName must be a managed DLL leaf.");
        if (Dependencies.Length > 256)
            throw new InvalidDataException("Too many plugin dependencies.");
        var dependencies = Dependencies.Select(item => item.ItemSpec).ToArray();
        if (dependencies.Any(d => !ValidId(d) || StringComparer.Ordinal.Equals(d, PluginId))
            || dependencies.Distinct(StringComparer.Ordinal).Count() != dependencies.Length)
            throw new InvalidDataException("Invalid, duplicate or self-referencing plugin dependencies.");

        var payload = JsonSerializer.SerializeToUtf8Bytes(new
        {
            id = PluginId, entryAssembly = TargetFileName, entryType = EntryType,
            apiVersion = 1, dependencies, sharedAssemblies = Array.Empty<string>(),
        });
        if (payload.Length > BoundedManifestResource.MaxManifestBytes)
            throw new InvalidDataException("Generated embedded manifest exceeds the resource limit.");
        return payload;
    }

    protected bool Report(Action work)
    {
        try { work(); return true; }
        catch (Exception error) when (error is InvalidDataException or IOException
                                      or UnauthorizedAccessException or ArgumentException)
        {
            Log.LogErrorFromException(error, showStackTrace: false);
            return false;
        }
    }
}

public sealed class StageEmbeddedManifest : EmbeddedManifestTask
{
    [Required] public string IntermediateOutputPath { get; set; } = "";
    public ITaskItem[] ExistingResources { get; set; } = [];
    [Output] public string OutputManifest { get; set; } = "";
    [Output] public string OutputStamp { get; set; } = "";

    public override bool Execute() => Report(() =>
    {
        if (ExistingResources.Any(item =>
            StringComparer.Ordinal.Equals(item.GetMetadata("LogicalName"), BoundedManifestResource.ResourceName) ||
            StringComparer.Ordinal.Equals(item.GetMetadata("ManifestResourceName"), BoundedManifestResource.ResourceName)))
            throw new InvalidDataException("Reserved SLForge.plugin.json resource must be owned only by the embedded target.");

        var data = RequestedBytes();
        var directory = Path.Combine(Path.GetFullPath(IntermediateOutputPath, ProjectDirectory), "slforge-embedded");
        for (DirectoryInfo? current = new(directory); current is not null; current = current.Parent)
            if (current.Exists && (current.Attributes & FileAttributes.ReparsePoint) != 0)
                throw new InvalidDataException("Embedded manifest intermediate directories must not be reparse points.");
        Directory.CreateDirectory(directory);
        OutputStamp = Path.Combine(directory, "compile-mode.stamp");
        if (data is not null)
        {
            OutputManifest = Path.Combine(directory, BoundedManifestResource.ResourceName);
            WriteIfChanged(OutputManifest, data);
        }
        // State is explicit even on opt-out: removing the resource item alone does
        // not reliably invalidate incremental compilation.
        WriteIfChanged(OutputStamp, data is null ? "disabled"u8.ToArray() : [.. "enabled:"u8, .. data]);
    });

    static void WriteIfChanged(string path, byte[] data)
    {
        if (File.Exists(path))
        {
            var current = new FileInfo(path);
            if ((current.Attributes & FileAttributes.ReparsePoint) != 0 ||
                current.Length > BoundedManifestResource.MaxManifestBytes + 8)
                throw new InvalidDataException("Unexpected existing embedded manifest intermediate.");
            using var input = File.OpenRead(path);
            if (input.Length == data.Length)
            {
                var bounded = new byte[data.Length];
                input.ReadExactly(bounded);
                if (input.ReadByte() == -1 && bounded.AsSpan().SequenceEqual(data)) return;
            }
        }

        var temp = Path.Combine(Path.GetDirectoryName(path)!, Guid.NewGuid().ToString("N") + ".tmp");
        try
        {
            using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                stream.Write(data);
            File.Move(temp, path, overwrite: true);
        }
        finally
        {
            if (File.Exists(temp)) File.Delete(temp);
        }
    }
}

public sealed class VerifyEmbeddedManifest : EmbeddedManifestTask
{
    [Required] public string AssemblyPath { get; set; } = "";

    public override bool Execute() => Report(() =>
    {
        var path = Path.GetFullPath(AssemblyPath, ProjectDirectory);
        if (!StringComparer.Ordinal.Equals(Path.GetFileName(path), TargetFileName))
            throw new InvalidDataException("Embedded manifest verifier must inspect the emitted entry DLL.");
        using var image = File.OpenRead(path);
        var actual = BoundedManifestResource.Read(image);
        var wanted = RequestedBytes();
        if (wanted is null ? actual is not null : actual is null || !actual.AsSpan().SequenceEqual(wanted))
            throw new InvalidDataException("Embedded manifest is missing, stale or not disabled. Rebuild before publishing without build.");
    });
}
