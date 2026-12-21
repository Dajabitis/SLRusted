using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.Build.Framework;

namespace SLForge.ManifestTool;

public sealed class GeneratePluginManifest : Microsoft.Build.Utilities.Task
{
    // Keep in sync with SLForge.PackageModel.PackageManifest.CurrentApiVersion.
    private const int ApiVersion = 2;
    private const int MaxManifestBytes = 1024 * 1024;
    private const string Generated = "generated";
    private const string ManualCopy = "manual-copy";
    private static readonly UTF8Encoding Utf8 = new(false, true);
    private static readonly StringComparer Paths = OperatingSystem.IsWindows()
        ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
    private static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        PropertyNameCaseInsensitive = true,
        WriteIndented = true
    };

    [Required] public string ProjectFile { get; set; } = "";
    [Required] public string ArtifactDirectory { get; set; } = "";
    [Required] public string TargetFileName { get; set; } = "";
    [Required] public string IntermediateOutputPath { get; set; } = "";
    public string? PluginId { get; set; }
    public string? EntryTypeOverride { get; set; }
    public ITaskItem[] CompilerReferences { get; set; } = [];
    public ITaskItem[] Dependencies { get; set; } = [];
    public ITaskItem[] SharedAssemblies { get; set; } = [];

    public override bool Execute()
    {
        try
        {
            Generate();
            return true;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or
            InvalidDataException or ArgumentException or BadImageFormatException or
            InvalidOperationException or JsonException or NotSupportedException)
        {
            Log.LogError($"SLForge manifest: {error.Message}");
            return false;
        }
    }

    private void Generate()
    {
        if (!IsDllName(TargetFileName))
            throw new InvalidDataException("TargetFileName must be a local .dll file name.");
        var project = Path.GetFullPath(ProjectFile);
        var projectDirectory = Path.GetDirectoryName(project)!;
        var artifactDirectory = Path.GetFullPath(ArtifactDirectory, projectDirectory);
        var assembly = Path.Combine(artifactDirectory, TargetFileName);
        if (!File.Exists(assembly))
            throw new FileNotFoundException($"The emitted assembly '{assembly}' was not found. Build or publish a managed DLL before generating a manifest.");

        var source = Path.Combine(projectDirectory, "plugin.json");
        var destination = Path.Combine(artifactDirectory, "plugin.json");
        using var types = new PluginTypeMetadata(assembly, CompilerReferences
            .Select(reference => Path.GetFullPath(reference.GetMetadata("FullPath"), projectDirectory)));

        if (Paths.Equals(source, destination))
        {
            var manualInPlace = ReadOptional(source) ??
                throw new InvalidDataException("Refusing to generate into the project source directory. Use a separate output directory.");
            ValidateExisting(manualInPlace, types);
            return;
        }

        // This is output bookkeeping, not a signature or a trust mechanism. Lock
        // cooperating invocations in the same project/obj before using a claim.
        var state = Path.Combine(Path.GetFullPath(IntermediateOutputPath, projectDirectory), "slforge-manifest");
        Directory.CreateDirectory(state);
        var keyPath = OperatingSystem.IsWindows() ? destination.ToUpperInvariant() : destination;
        var claimPath = Path.Combine(state, Digest(Utf8.GetBytes(keyPath)) + ".json");
        var lockPath = claimPath + ".lock";
        CheckOrdinaryFileIfPresent(lockPath);
        using var lease = new FileStream(lockPath, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None);
        var current = ReadOptional(destination);
        var sourceBytes = ReadOptional(source);
        var claimBytes = ReadOptional(claimPath);
        var claim = ReadClaim(claimBytes);
        var claimed = current is not null && claim is not null &&
            Paths.Equals(claim.Project, project) && Paths.Equals(claim.Destination, destination) &&
            Paths.Equals(claim.Source, source) && claim.Sha256 == Digest(current);
        var generated = claimed && claim!.Kind == Generated;
        var stagedManual = claimed && claim!.Kind == ManualCopy;

        if (sourceBytes is null && current is not null && !generated)
        {
            // An unowned output or an earlier manual copy is not ours to replace.
            ValidateExisting(current, types);
            return;
        }

        byte[] desired;
        string kind;
        if (sourceBytes is not null)
        {
            ValidateExisting(sourceBytes, types);
            desired = sourceBytes; // keep exact spelling, formatting, encoding and bytes
            kind = ManualCopy;
        }
        else
        {
            var id = PluginId;
            var dependencies = Dependencies.Select(item => item.ItemSpec).ToArray();
            var shared = SharedAssemblies.Select(item => item.ItemSpec).ToArray();
            ValidateFields(id, dependencies, shared);
            var entry = types.Select(string.IsNullOrEmpty(EntryTypeOverride) ? null : EntryTypeOverride, manual: false);
            desired = Serialize(new Manifest(id, TargetFileName, entry, ApiVersion, dependencies, shared));
            kind = Generated;
        }

        var identical = current is not null && current.AsSpan().SequenceEqual(desired);
        if (current is not null && !identical && !generated && !(stagedManual && sourceBytes is not null))
            throw new InvalidDataException($"'{destination}' already exists and is not an unchanged output owned by this task. It was not overwritten. Use a fresh output directory.");

        if (!identical)
        {
            if (sourceBytes is not null && !SameBytes(sourceBytes, ReadOptional(source)))
                throw new IOException("The source manifest changed while it was being validated.");
            WriteAtomic(destination, desired, current);
        }
        else if (!generated && !stagedManual)
        {
            return; // identical unowned bytes never confer authority to update later
        }

        var wantedClaim = Serialize(new OutputClaim(project, source, destination, kind, Digest(desired)));
        if (!SameBytes(claimBytes, wantedClaim)) WriteAtomic(claimPath, wantedClaim, claimBytes);
    }

    private void ValidateExisting(byte[] bytes, PluginTypeMetadata types)
    {
        using var input = new MemoryStream(bytes, writable: false);
        using var reader = new StreamReader(input, Utf8, detectEncodingFromByteOrderMarks: true);
        var manifest = JsonSerializer.Deserialize<Manifest>(reader.ReadToEnd(), Json)
            ?? throw new InvalidDataException("Empty plugin.json.");
        ValidateFields(manifest.Id, manifest.Dependencies ?? [], manifest.SharedAssemblies ?? []);
        if (manifest.ApiVersion != ApiVersion)
            throw new InvalidDataException($"plugin.json must have apiVersion {ApiVersion}; recompile the plugin against the current SLForge SDK.");
        if (!IsDllName(manifest.EntryAssembly) ||
            !string.Equals(manifest.EntryAssembly, TargetFileName, StringComparison.Ordinal))
            throw new InvalidDataException($"plugin.json entryAssembly must equal the emitted TargetFileName '{TargetFileName}'.");
        if (string.IsNullOrWhiteSpace(manifest.EntryType))
            throw new InvalidDataException("plugin.json requires an exact entryType.");
        // The current host can resolve an explicitly named non-public type with
        // a public ctor. Auto-discovery/explicit generation options are stricter.
        types.Select(manifest.EntryType, manual: true);
    }

    private static void ValidateFields(string? id, string[] dependencies, string[] shared)
    {
        if (!IsId(id)) throw new InvalidDataException("An explicit valid plugin ID is required (SLForgePluginId for generated manifests).");
        if (dependencies.Any(d => !IsId(d)) || dependencies.Contains(id!, StringComparer.Ordinal) ||
            dependencies.Distinct(StringComparer.Ordinal).Count() != dependencies.Length)
            throw new InvalidDataException("Invalid, duplicate or self-referencing plugin dependencies.");
        if (shared.Any(f => !IsDllName(f) || StringComparer.OrdinalIgnoreCase.Equals(f, "SLForge.SDK.dll")) ||
            shared.Distinct(StringComparer.OrdinalIgnoreCase).Count() != shared.Length)
            throw new InvalidDataException("Invalid or duplicate sharedAssemblies; do not list SLForge.SDK.dll.");
    }

    private static bool IsId(string? id) =>
        !string.IsNullOrEmpty(id) && id is not ("." or "..") && Utf8.GetByteCount(id) <= 128 &&
        !id.Any(c => char.IsWhiteSpace(c) || char.IsControl(c) || c is '/' or '\\');

    private static bool IsDllName(string? name) =>
        !string.IsNullOrWhiteSpace(name) && name.EndsWith(".dll", StringComparison.OrdinalIgnoreCase) &&
        name.IndexOfAny(['/', '\\', ':']) < 0 && !name.Any(char.IsControl);

    private static byte[] Serialize<T>(T value)
    {
        var bytes = Utf8.GetBytes(JsonSerializer.Serialize(value, Json) + "\n");
        if (bytes.Length > MaxManifestBytes) throw new InvalidDataException("Generated manifest or output receipt is too large.");
        return bytes;
    }
    private static string Digest(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes));
    private static bool SameBytes(byte[]? a, byte[]? b) =>
        a is null ? b is null : b is not null && a.AsSpan().SequenceEqual(b);

    private static OutputClaim? ReadClaim(byte[]? bytes)
    {
        if (bytes is null) return null;
        try { return JsonSerializer.Deserialize<OutputClaim>(bytes, Json); }
        catch (JsonException) { return null; } // no claim, no permission to replace existing bytes
    }

    private static void CheckOrdinaryFileIfPresent(string path)
    {
        FileAttributes flags;
        try { flags = File.GetAttributes(path); }
        catch (FileNotFoundException) { return; }
        catch (DirectoryNotFoundException) { return; }
        if ((flags & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0)
            throw new IOException($"Expected a regular file, not a directory or link: '{path}'.");
    }

    private static byte[]? ReadOptional(string path)
    {
        CheckOrdinaryFileIfPresent(path);
        FileStream input;
        try { input = File.OpenRead(path); }
        catch (FileNotFoundException) { return null; }
        catch (DirectoryNotFoundException) { return null; }
        using (input)
        {
            if (input.Length > MaxManifestBytes) throw new InvalidDataException($"File is too large: '{path}'.");
            var bytes = new byte[(int)input.Length];
            input.ReadExactly(bytes);
            if (input.ReadByte() != -1) throw new IOException($"File changed while being read: '{path}'.");
            return bytes;
        }
    }

    private static void WriteAtomic(string path, byte[] bytes, byte[]? expected)
    {
        var temp = Path.Combine(Path.GetDirectoryName(path)!, ".slforge-manifest-" + Guid.NewGuid().ToString("N"));
        var ownsTemp = false;
        try
        {
            using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                ownsTemp = true;
                stream.Write(bytes);
                stream.Flush(flushToDisk: true);
            }
            if (!SameBytes(expected, ReadOptional(path)))
                throw new IOException($"File changed before staging: '{path}'.");
            File.Move(temp, path, overwrite: expected is not null);
            ownsTemp = false;
        }
        finally
        {
            if (ownsTemp) File.Delete(temp);
        }
    }

    private sealed record Manifest(string? Id, string? EntryAssembly, string? EntryType, int ApiVersion,
        string[]? Dependencies, string[]? SharedAssemblies);

    private sealed record OutputClaim(string Project, string Source, string Destination, string Kind, string Sha256);
}
