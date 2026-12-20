using System.Security.Cryptography;
using System.Text.Json;
using SLForge.Host.Loader;
using SLForge.InProcess;

namespace SLForge.Host.Packages;

/// <summary>Inventories approved packages together. Unsupported legacy layouts are refused without switching providers.</summary>
public sealed class ManagedPackageBatch
{
    public const int MaxScopeBytes = 64 * 1024;

    public sealed record Refusal(string? Id, string Origin, string Reason);
    private sealed record Source(PluginDiscoveryPlan.Candidate Claim, Func<PluginImageSource> Open);
    private readonly List<Source> sources = [];
    private readonly List<Refusal> scanIssues = [];

    private ManagedPackageBatch() { }

    public static ManagedPackageBatch Capture(string scope, bool embeddedEnabled, Type pluginContract)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        if (!Path.IsPathFullyQualified(scope)) throw new ArgumentException("Expected an absolute installation scope.", nameof(scope));
        string root = Path.TrimEndingDirectorySeparator(Path.GetFullPath(scope));
        EmbeddedScopeSnapshot.CheckDirectory(root);
        var batch = new ManagedPackageBatch();
        var contracts = EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly);
        if (embeddedEnabled) batch.CaptureEmbedded(root, contracts, pluginContract, null);
        batch.CaptureLegacy(Path.Combine(root, "Plugins"), contracts, pluginContract, embeddedEnabled, null);
        return batch;
    }

    /// <summary>Inventory all explicit global/port plugin directories together before resolving IDs or enabling plugins.</summary>
    public static ManagedPackageBatch CaptureConfigured(ReadOnlyMemory<byte> utf8Scopes, Type pluginContract)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        IReadOnlyList<InstallationScope> scopes = InstallationScope.Read(utf8Scopes);
        var batch = new ManagedPackageBatch();
        var contracts = EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly);
        bool mixed = scopes.Any(scope => scope.EmbeddedRoot is not null);
        foreach (InstallationScope scope in scopes)
        {
            batch.CaptureLegacy(scope.Plugins, contracts, pluginContract, mixed, scope);
            if (scope.EmbeddedRoot is { } root) batch.CaptureEmbedded(root, contracts, pluginContract, scope);
        }
        return batch;
    }

    private void CaptureEmbedded(string root, IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts,
        Type pluginContract, InstallationScope? storage)
    {
        var snapshot = EmbeddedScopeSnapshot.Capture(root);
        foreach (var refusal in snapshot.Rejected) scanIssues.Add(new(null, refusal.Path, refusal.Reason));
        foreach (var entry in snapshot.Plugins)
        {
            if (sources.Count >= PluginDiscoveryPlan.MaxCandidates) throw new InvalidDataException("Too many plugin claims.");
            sources.Add(new(new(entry.Origin, entry.Manifest, PluginDiscoveryPlan.Layout.EmbeddedFlatDll),
                () => EmbeddedPackages.Bind(root, entry, snapshot.Dependencies, contracts, pluginContract) with
                {
                    Storage = storage?.EmbeddedStorage(entry.Manifest.Id)
                }));
        }
    }

    private void CaptureLegacy(string packages, IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts,
        Type pluginContract, bool embeddedEnabled, InstallationScope? storage)
    {
        if (!Directory.Exists(packages))
        {
            if (File.Exists(packages)) throw new InvalidDataException("The plugin root is not a directory.");
            return;
        }
        EmbeddedScopeSnapshot.CheckDirectory(packages);
        var names = OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
        var directories = Directory.EnumerateDirectories(packages).Take(PluginDiscoveryPlan.MaxCandidates + 1)
            .Order(StringComparer.Ordinal).ToArray();
        if (directories.Length > PluginDiscoveryPlan.MaxCandidates)
            throw new InvalidDataException("Too many directories for a bounded package inventory.");

        foreach (string directory in directories)
        {
            Manifest manifest;
            byte[] manifestBytes;
            try
            {
                EmbeddedScopeSnapshot.CheckDirectory(directory);
                string manifestPath = Path.Combine(directory, "plugin.json");
                try { _ = File.GetAttributes(manifestPath); }
                catch (FileNotFoundException) { continue; }
                manifestBytes = EmbeddedScopeSnapshot.ReadStableLeaf(manifestPath, directory, 64 * 1024);
                manifest = LegacyPackages.Parse(manifestBytes);
            }
            catch (Exception e) when (IsInputError(e))
            {
                scanIssues.Add(new(null, directory, e.Message));
                continue;
            }

            if (sources.Count == PluginDiscoveryPlan.MaxCandidates)
                throw new InvalidDataException("Too many packages to establish a complete scope inventory.");
            // Preserve a readable manifest's ID claim even when its DLL or closure is invalid.
            var claim = new PluginDiscoveryPlan.Candidate(directory, manifest, PluginDiscoveryPlan.Layout.LegacySidecarDirectory);
            try
            {
                if (manifest.ApiVersion != 1 || !PackageManifest.IsDllName(manifest.EntryAssembly) || manifest.SharedAssemblies is { Length: > 0 })
                    throw new InvalidDataException("This managed package has an unsupported entry, API version or shared assembly requirement.");
                var extra = Directory.EnumerateFileSystemEntries(directory).FirstOrDefault(path =>
                    !names.Equals(Path.GetFileName(path), "plugin.json") && !names.Equals(Path.GetFileName(path), manifest.EntryAssembly));
                if (extra is not null) throw new InvalidDataException("Legacy package has additional files and needs its original provider.");
                string manifestHash = Convert.ToHexString(SHA256.HashData(manifestBytes));
                string imageHash = Convert.ToHexString(SHA256.HashData(EmbeddedScopeSnapshot.ReadStableLeaf(
                    Path.Combine(directory, manifest.EntryAssembly), directory, EmbeddedManifestReader.MaxImageBytes)));
                sources.Add(new(claim, () =>
                {
                    LegacyPackages.ReadPinnedLeaf(directory, "plugin.json", 64 * 1024, manifestHash);
                    byte[] image = LegacyPackages.ReadPinnedLeaf(directory, manifest.EntryAssembly, EmbeddedManifestReader.MaxImageBytes, imageHash);
                    var policy = embeddedEnabled ? LegacyPackages.EmbeddedManifestPolicy.RequireAgreement : LegacyPackages.EmbeddedManifestPolicy.Ignore;
                    return LegacyPackages.Bind(manifest, image, contracts, pluginContract, policy) with
                    {
                        Storage = storage?.LegacyStorage(Path.GetFileName(directory))
                    };
                }));
            }
            catch (Exception e) when (IsInputError(e))
            {
                string reason = e.Message;
                sources.Add(new(claim, () => throw new InvalidDataException(reason)));
            }
        }
    }

    /// <summary>Admit unique dependency-ordered packages to the existing loader. A failed provider never makes its dependents eligible.</summary>
    public IReadOnlyList<Refusal> LoadAvailable<T>(PluginManager<T> host) where T : class
    {
        ArgumentNullException.ThrowIfNull(host);
        var live = new HashSet<string>(StringComparer.Ordinal);
        using (var view = host.EnterCallbacks())
            for (int i = 0; i < view.Count; i++) live.Add(view[i].Owner.Id);
        var byClaim = sources.ToDictionary(source => source.Claim);
        var plan = PluginDiscoveryPlan.Create(byClaim.Keys.ToArray(), live);
        var rejected = new List<Refusal>(scanIssues);
        foreach (var refusal in plan.Rejected)
            foreach (string origin in refusal.Origins) rejected.Add(new(refusal.Id, origin, refusal.Reason));
        foreach (var claim in plan.Ordered)
        {
            try
            {
                foreach (string id in claim.Manifest.Dependencies ?? [])
                    if (!live.Contains(id)) throw new InvalidOperationException($"Required plugin '{id}' was not activated.");
                host.Load(claim.Manifest.Id, byClaim[claim].Open());
                live.Add(claim.Manifest.Id);
            }
            catch (Exception e) when (e is not (OutOfMemoryException or OperationCanceledException))
            {
                string reason;
                try { reason = e.Message; }
                catch (Exception) { reason = "The plugin exception did not provide a readable message."; }
                rejected.Add(new(claim.Manifest.Id, claim.Origin, reason));
            }
        }
        return rejected.AsReadOnly();
    }

    private static bool IsInputError(Exception error) =>
        error is IOException or UnauthorizedAccessException or InvalidDataException or ArgumentException or BadImageFormatException or JsonException;
}
