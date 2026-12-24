using System.Collections.Immutable;
using System.Text.Json;
using SLForge.Host.Loader;
using SLForge.PackageModel;

namespace SLForge.Host.Packages;

/// <summary>Inventories approved packages together. Unsupported legacy layouts are refused without switching providers.</summary>
public sealed class ManagedPackageBatch
{
    public const int MaxScopeBytes = 64 * 1024;

    public sealed record Refusal(string? Id, string Origin, string Reason);
    private sealed record Source(PluginDiscoveryPlan.Candidate Claim, Func<PluginImageSource> Open)
    {
        /// <summary>The package's directory, or its archive without the extension.</summary>
        internal string? Name { get; init; }
    }
    private readonly List<Source> sources = [];
    private readonly List<Refusal> scanIssues = [];
    private readonly HashSet<string>? refusedEmbeddedIds;

    private ManagedPackageBatch(bool retainRefusedEmbeddedIds = false)
    {
        if (retainRefusedEmbeddedIds) refusedEmbeddedIds = new(StringComparer.Ordinal);
    }

    public static ManagedPackageBatch Capture(string scope, bool embeddedEnabled, Type pluginContract)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        if (!Path.IsPathFullyQualified(scope)) throw new ArgumentException("Expected an absolute installation scope.", nameof(scope));
        string root = Path.TrimEndingDirectorySeparator(Path.GetFullPath(scope));
        EmbeddedScopeSnapshot.CheckDirectory(root);
        var batch = new ManagedPackageBatch();
        var contracts = EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly);
        if (embeddedEnabled) batch.CaptureEmbedded(root, contracts, pluginContract, null);
        batch.CaptureSidecar(Path.Combine(root, "Plugins"), contracts, pluginContract, embeddedEnabled, null);
        return batch;
    }

    /// <summary>Inventory all explicit global/port plugin directories together before resolving IDs or enabling plugins.</summary>
    public static ManagedPackageBatch CaptureConfigured(ReadOnlyMemory<byte> utf8Scopes, Type pluginContract) =>
        CaptureConfigured(utf8Scopes, pluginContract, retainRefusedEmbeddedIds: false);

    private static ManagedPackageBatch CaptureConfigured(ReadOnlyMemory<byte> utf8Scopes, Type pluginContract,
        bool retainRefusedEmbeddedIds)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        IReadOnlyList<InstallationScope> scopes = InstallationScope.Read(utf8Scopes);
        var batch = new ManagedPackageBatch(retainRefusedEmbeddedIds);
        var contracts = EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly);
        bool mixed = scopes.Any(scope => scope.EmbeddedRoot is not null);
        foreach (InstallationScope scope in scopes)
        {
            batch.CaptureSidecar(scope.Plugins, contracts, pluginContract, mixed, scope);
            if (scope.EmbeddedRoot is { } root) batch.CaptureEmbedded(root, contracts, pluginContract, scope);
        }
        return batch;
    }

    // Prepare the same configured inventory before an installed host is reserved.
    // Activation is one-shot and only the origin selector (not this batch) survives it.
    internal static ConfiguredStartup CaptureConfiguredForReload(ReadOnlyMemory<byte> utf8Scopes, Type pluginContract) =>
        ConfiguredStartup.Capture(utf8Scopes, pluginContract);

    internal static (IReadOnlyList<Refusal> Refusals, Func<string, PluginImageSource> Recapture)
        LoadConfiguredWithReload<T>(ReadOnlyMemory<byte> utf8Scopes, Type pluginContract, PluginManager<T> host) where T : class =>
        CaptureConfiguredForReload(utf8Scopes, pluginContract).Activate(host);

    internal sealed class ConfiguredStartup
    {
        private ManagedPackageBatch? captured;
        private readonly ReadOnlyMemory<byte> scopes;
        private readonly Type pluginContract;
        private readonly Dictionary<string, (string Origin, PluginDiscoveryPlan.Layout Layout)> installed = new(StringComparer.Ordinal);

        private ConfiguredStartup(ManagedPackageBatch captured, ReadOnlyMemory<byte> scopes, Type pluginContract)
        {
            this.captured = captured;
            this.scopes = scopes;
            this.pluginContract = pluginContract;
        }

        internal static ConfiguredStartup Capture(ReadOnlyMemory<byte> utf8Scopes, Type pluginContract)
        {
            if (utf8Scopes.Length is 0 or > MaxScopeBytes)
                throw new InvalidDataException("Missing or oversized scope inventory.");

            byte[] scopes = utf8Scopes.ToArray();
            return new(CaptureConfigured(scopes, pluginContract), scopes, pluginContract);
        }

        internal (IReadOnlyList<Refusal> Refusals, Func<string, PluginImageSource> Recapture)
            Activate<T>(PluginManager<T> host) where T : class
        {
            var batch = Interlocked.Exchange(ref captured, null) ??
                throw new InvalidOperationException("The startup package inventory was already used.");
            var refusals = batch.LoadAvailable(host, installed);
            return (refusals, BindRecapture(scopes, pluginContract, installed));
        }

        internal void Load<T>(PluginManager<T> host, string request) where T : class
        {
            var batch = CaptureConfigured(scopes, pluginContract, retainRefusedEmbeddedIds: true);
            var comparer = OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
            var matches = batch.sources.Where(source => source.Claim.Manifest.Id == request ||
                (source.Name is { } name && comparer.Equals(name, request))).Take(2).ToArray();
            if (matches.Length != 1)
                throw new InvalidDataException($"Expected one package for '{request}' in the configured scopes.");
            Source selected = matches[0];
            string id = selected.Claim.Manifest.Id;
            if (batch.sources.Count(source => source.Claim.Manifest.Id == id) != 1 ||
                batch.refusedEmbeddedIds?.Contains(id) == true)
                throw new InvalidDataException($"Plugin ID '{id}' is ambiguous in the configured scopes.");
            if (installed.TryGetValue(id, out var previous))
            {
                if (previous.Layout != selected.Claim.Format || !comparer.Equals(previous.Origin, selected.Claim.Origin))
                    throw new InvalidDataException($"Plugin '{id}' was relocated or changed its package layout.");
            }
            else if (installed.Count >= PluginDiscoveryPlan.MaxCandidates)
            {
                throw new InvalidOperationException("The configured package origin inventory is full.");
            }
            host.LoadDiscovered(id,
                ImmutableArray.CreateRange(selected.Claim.Manifest.Dependencies ?? []), selected.Open);
            installed[id] = (selected.Claim.Origin, selected.Claim.Format);
        }
    }

    // Only the original bounded scope bytes, contract type and admitted origin names are kept.
    private static Func<string, PluginImageSource> BindRecapture(ReadOnlyMemory<byte> scopes, Type pluginContract,
        IReadOnlyDictionary<string, (string Origin, PluginDiscoveryPlan.Layout Layout)> installed) =>
        id => RecaptureInstalled(scopes, pluginContract, installed, id);

    private static PluginImageSource RecaptureInstalled(ReadOnlyMemory<byte> scopes, Type pluginContract,
        IReadOnlyDictionary<string, (string Origin, PluginDiscoveryPlan.Layout Layout)> installed, string id)
    {
        if (!installed.TryGetValue(id, out var expected))
            throw new InvalidOperationException($"Plugin '{id}' has no admitted package origin.");

        var batch = CaptureConfigured(scopes, pluginContract, retainRefusedEmbeddedIds: true);
        var pathComparer = OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
        var matches = batch.sources.Where(source => StringComparer.Ordinal.Equals(source.Claim.Manifest.Id, id))
            .Take(2).ToArray();
        // A strictly parsed embedded ID can still represent another claimant, even if its layout was refused.
        if (matches.Length > 1 || (matches.Length == 1 && batch.refusedEmbeddedIds?.Contains(id) == true))
            throw new InvalidDataException($"Plugin ID '{id}' is ambiguous in the configured scopes.");
        if (matches.Length == 0)
        {
            var refusal = batch.scanIssues.FirstOrDefault(issue => pathComparer.Equals(issue.Origin, expected.Origin));
            throw new InvalidDataException(refusal is null
                ? $"Plugin '{id}' has no readable claim at its approved package origin."
                : $"Approved package origin for '{id}' was refused: {refusal.Reason}");
        }

        Source selected = matches[0];
        if (selected.Claim.Format != expected.Layout || !pathComparer.Equals(selected.Claim.Origin, expected.Origin))
            throw new InvalidDataException($"Plugin '{id}' was relocated or changed its package layout.");
        return selected.Open();
    }

    private void CaptureEmbedded(string root, IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts,
        Type pluginContract, InstallationScope? storage)
    {
        var snapshot = EmbeddedScopeSnapshot.Capture(root);
        foreach (var refusal in snapshot.Rejected)
        {
            scanIssues.Add(new(null, refusal.Path, refusal.Reason));
            if (refusal.ValidatedPluginId is { } id) refusedEmbeddedIds?.Add(id);
        }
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

    private void CaptureSidecar(string packages, IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts,
        Type pluginContract, bool embeddedEnabled, InstallationScope? storage)
    {
        if (!Directory.Exists(packages))
        {
            if (File.Exists(packages)) throw new InvalidDataException("The plugin root is not a directory.");
            return;
        }
        EmbeddedScopeSnapshot.CheckDirectory(packages);
        var archives = Directory.EnumerateFiles(packages)
            .Where(file => Path.GetExtension(file).Equals(ZipFiles.Extension, StringComparison.OrdinalIgnoreCase));
        var origins = Directory.EnumerateDirectories(packages).Select(path => (Path: path, IsArchive: false))
            .Concat(archives.Select(path => (Path: path, IsArchive: true))).Take(PluginDiscoveryPlan.MaxCandidates + 1)
            .OrderBy(origin => origin.Path, StringComparer.Ordinal).ToArray();
        if (origins.Length > PluginDiscoveryPlan.MaxCandidates)
            throw new InvalidDataException("Too many packages for a bounded package inventory.");

        foreach (string archive in Directory.EnumerateFiles(packages).Where(ZipFiles.IsOtherArchive)
            .Take(PluginDiscoveryPlan.MaxCandidates).Order(StringComparer.Ordinal))
            scanIssues.Add(new(null, archive, $"{Path.GetExtension(archive)} archives are not supported, pack the plugin as {ZipFiles.Extension}."));

        foreach (var (origin, isArchive) in origins)
        {
            string name = isArchive ? Path.GetFileNameWithoutExtension(origin) : Path.GetFileName(origin);
            Func<PackageFiles> openFiles = isArchive ? () => new ZipFiles(origin) : () => new DirectoryFiles(origin);
            Manifest manifest;
            byte[] manifestBytes;
            try
            {
                if (!isArchive) EmbeddedScopeSnapshot.CheckDirectory(origin);
                PackageFiles files = openFiles();
                if (!isArchive && !files.Contains(SidecarPackages.ManifestLeaf)) continue;
                manifestBytes = SidecarPackages.ReadManifest(files);
                manifest = SidecarPackages.Parse(manifestBytes);
            }
            catch (Exception e) when (IsInputError(e))
            {
                scanIssues.Add(new(null, origin, e.Message));
                continue;
            }

            if (sources.Count == PluginDiscoveryPlan.MaxCandidates)
                throw new InvalidDataException("Too many packages to establish a complete scope inventory.");
            // Preserve a readable manifest's ID claim even when its DLL or closure is invalid.
            var claim = new PluginDiscoveryPlan.Candidate(origin, manifest, PluginDiscoveryPlan.Layout.SidecarDirectory);
            try
            {
                if (!PackageManifest.IsDllName(manifest.EntryAssembly))
                    throw new InvalidDataException("This managed package has an unsupported entry assembly requirement.");
                if (manifest.ApiVersion != PackageManifest.CurrentApiVersion)
                    throw new InvalidDataException(PackageManifest.ApiVersionRefusal(manifest.ApiVersion));
                var policy = embeddedEnabled ? SidecarPackages.EmbeddedManifestPolicy.RequireAgreement : SidecarPackages.EmbeddedManifestPolicy.Ignore;
                var openPinnedPackage = SidecarPackages.Pin(openFiles, manifest, manifestBytes, contracts, pluginContract, policy,
                    storage?.Dependencies);
                sources.Add(new(claim, storage is null ? openPinnedPackage : () => openPinnedPackage() with
                {
                    Storage = storage.SidecarStorage(name)
                }) { Name = name });
            }
            catch (Exception e) when (IsInputError(e))
            {
                string reason = e.Message;
                sources.Add(new(claim, () => throw new InvalidDataException(reason)) { Name = name });
            }
        }
    }

    /// <summary>Admit unique dependency-ordered packages to the existing loader. A failed provider never makes its dependents eligible.</summary>
    public IReadOnlyList<Refusal> LoadAvailable<T>(PluginManager<T> host) where T : class =>
        LoadAvailable(host, null);

    private IReadOnlyList<Refusal> LoadAvailable<T>(PluginManager<T> host,
        Dictionary<string, (string Origin, PluginDiscoveryPlan.Layout Layout)>? installed) where T : class
    {
        ArgumentNullException.ThrowIfNull(host);
        var initiallyActive = new HashSet<string>(StringComparer.Ordinal);
        using (var view = host.EnterCallbacks())
            for (int i = 0; i < view.Count; i++) initiallyActive.Add(view[i].Owner.Id);
        var byClaim = sources.ToDictionary(source => source.Claim);
        var plan = PluginDiscoveryPlan.Create(byClaim.Keys.ToArray(), initiallyActive);
        var rejected = new List<Refusal>(scanIssues);
        foreach (var refusal in plan.Rejected)
            foreach (string origin in refusal.Origins) rejected.Add(new(refusal.Id, origin, refusal.Reason));
        foreach (var claim in plan.Ordered)
        {
            try
            {
                host.LoadDiscovered(claim.Manifest.Id, ImmutableArray.CreateRange(claim.Manifest.Dependencies ?? []),
                    byClaim[claim].Open);
            }
            catch (Exception e) when (e is not (OutOfMemoryException or OperationCanceledException))
            {
                string reason;
                try { reason = e.Message; }
                catch (Exception) { reason = "The plugin exception did not provide a readable message."; }
                rejected.Add(new(claim.Manifest.Id, claim.Origin, reason));
                continue;
            }

            installed?.Add(claim.Manifest.Id, (claim.Origin, claim.Format));
        }
        return rejected.AsReadOnly();
    }

    private static bool IsInputError(Exception error) =>
        error is IOException or UnauthorizedAccessException or InvalidDataException or ArgumentException or BadImageFormatException or JsonException;
}
