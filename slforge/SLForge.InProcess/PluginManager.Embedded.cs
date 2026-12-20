using System.Runtime.Loader;
using System.Security.Cryptography;
using SLForge.SDK.Plugin;

namespace SLForge.InProcess;

sealed unsafe partial class PluginManager
{
    sealed record EmbeddedGeneration(Scope Scope, EmbeddedScopeSnapshot.Entry Entry, EmbeddedAssemblyPlan Plan);
    sealed record MixedCandidate(PluginDiscoveryPlan.Candidate Candidate, Action Load, EmbeddedInputs? Embedded = null);
    sealed record EmbeddedInputs(Scope Scope, EmbeddedScopeSnapshot.Entry Entry, EmbeddedDependencyCatalog Dependencies);

    // EmbeddedRoot is an explicit opt-in managed scope field. Its only new package
    // locations are flat Plugins and Dependencies; existing per-plugin sidecar
    // directories are still scanned by legacy rules, never by the flat scanner.
    List<MixedCandidate> CollectMixedCandidates(List<string>? unreadableScopes = null)
    {
        var candidates = new List<MixedCandidate>();
        foreach (var scope in scopes.Values.OrderBy(s => s.Plugins,StringComparer.Ordinal))
        {
            var root = Path.GetFullPath(scope.Plugins);
            if (Directory.Exists(root))
            {
                try
                {
                    foreach (var directory in Directory.GetDirectories(root).Order(StringComparer.Ordinal))
                    {
                        if (!File.Exists(Path.Combine(directory,"plugin.json"))) continue;
                        try
                        {
                            if (new DirectoryInfo(directory).ResolveLinkTarget(false) is not null)
                                throw new InvalidDataException("Plugin directory must be a direct child of its scope.");
                            var manifest = ReadManifest(directory);
                            candidates.Add(new MixedCandidate(new PluginDiscoveryPlan.Candidate(directory,manifest,
                                PluginDiscoveryPlan.Layout.LegacySidecarDirectory),() => LoadPinnedLegacy(directory,manifest)));
                        }
                        catch (Exception error) { Console.Error.WriteLine($"SLForge discovery {directory}: {error.Message}"); }
                    }
                }
                catch (Exception error) { unreadableScopes?.Add(root); Console.Error.WriteLine($"SLForge discovery {root}: {error.Message}"); }
            }

            if (scope.EmbeddedRoot is not { } embeddedRoot) continue;
            try
            {
                var snapshot = EmbeddedScopeSnapshot.Capture(embeddedRoot);
                foreach (var refused in snapshot.Rejected)
                    Console.Error.WriteLine($"SLForge embedded discovery {refused.Path}: {refused.Reason}");
                foreach (var entry in snapshot.Plugins)
                    candidates.Add(new MixedCandidate(new PluginDiscoveryPlan.Candidate(entry.Origin,entry.Manifest,
                        PluginDiscoveryPlan.Layout.EmbeddedFlatDll),() => LoadEmbedded(scope,entry,snapshot.Dependencies),
                        new(scope,entry,snapshot.Dependencies)));
            }
            catch (Exception error) { unreadableScopes?.Add(embeddedRoot); Console.Error.WriteLine($"SLForge embedded discovery {embeddedRoot}: {error.Message}"); }
        }

        return candidates;
    }

    bool MixedDiscoveryEnabled => scopes.Values.Any(scope => scope.EmbeddedRoot is not null);

    MixedCandidate RequireUniqueMixedIdentity(string id,string expectedOrigin)
    {
        var comparer = OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
        var unreadable = new List<string>();
        var claims = CollectMixedCandidates(unreadable).Where(item => item.Candidate.Manifest.Id == id).ToArray();
        if (unreadable.Count != 0)
            throw new InvalidDataException($"Cannot verify uniqueness of plugin ID {id}: unreadable scopes {string.Join(", ",unreadable)}.");
        if (claims.Length != 1 || !comparer.Equals(claims[0].Candidate.Origin,expectedOrigin))
            throw new InvalidDataException($"Plugin ID {id} is missing, relocated, or ambiguous across mixed scopes.");
        return claims[0];
    }

    void LoadMixedScopes()
    {
        var candidates = CollectMixedCandidates();
        var preflight = PluginDiscoveryPlan.Create(candidates.Select(c => c.Candidate).ToArray(),
            plugins.Keys.ToHashSet(StringComparer.Ordinal));
        foreach (var refused in preflight.Rejected)
            Console.Error.WriteLine($"SLForge loading {refused.Id}: {refused.Reason} ({string.Join(", ",refused.Origins)})");
        foreach (var candidate in preflight.Ordered)
        {
            try
            {
                if ((candidate.Manifest.Dependencies ?? []).Any(id => !plugins.ContainsKey(id)))
                    throw new InvalidOperationException("Dependency failed to activate.");
                candidates.Single(item => ReferenceEquals(item.Candidate,candidate)).Load();
            }
            catch (Exception error) { Console.Error.WriteLine($"SLForge loading {candidate.Manifest.Id}: {error}"); }
        }
    }

    static bool SameManifest(Manifest left,Manifest right) =>
        left.Id == right.Id && left.EntryAssembly == right.EntryAssembly &&
        left.EntryType == right.EntryType && left.ApiVersion == right.ApiVersion &&
        (left.Dependencies ?? []).SequenceEqual(right.Dependencies ?? [],StringComparer.Ordinal) &&
        (left.SharedAssemblies ?? []).SequenceEqual(right.SharedAssemblies ?? [],StringComparer.Ordinal);

    void LoadPinnedLegacy(string directory, Manifest discovered)
    {
        var shadow = CopyShadow(directory);
        try
        {
            var staged = ReadManifest(shadow);
            if (!SameManifest(discovered,staged) || !PackageManifest.IsDllName(staged.EntryAssembly))
                throw new InvalidDataException("Legacy manifest changed between discovery and the staged copy.");
            Activate(Prepare(directory,shadow,null));
        }
        catch { RetireShadow(shadow); throw; }
    }

    void LoadEmbedded(Scope scope, EmbeddedScopeSnapshot.Entry entry, EmbeddedDependencyCatalog dependencies)
    {
        if (plugins.ContainsKey(entry.Manifest.Id))
            throw new InvalidOperationException("Embedded plugin identity is already active.");
        var prepared = PrepareEmbedded(scope,entry,dependencies);
        try { Activate(prepared); }
        catch { RetireShadow(prepared.Shadow); throw; }
    }

    Prepared PrepareEmbedded(Scope scope, EmbeddedScopeSnapshot.Entry entry, EmbeddedDependencyCatalog dependencies)
    {
        var manifest = entry.Manifest;
        EmbeddedScopeSnapshot.VerifyUnchangedEntry(scope.EmbeddedRoot!,entry);
        foreach (var dependency in manifest.Dependencies ?? [])
            if (dependency == manifest.Id || !plugins.ContainsKey(dependency))
                throw new InvalidOperationException($"Missing or cyclic dependency: {dependency}");
        foreach (var path in retiredShadows.ToArray()) RetireShadow(path);
        if (retiredShadows.Count(path => !SharedPinned(path)) >= RetiredShadowLimit)
            throw new InvalidOperationException("Too many retained plugin generations; restart required.");
        var shadow = Path.Combine(Path.GetTempPath(),"SLForge",System.Environment.ProcessId.ToString(),
            Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(shadow);
        try
        {
            var target = Path.Combine(shadow,manifest.EntryAssembly);
            using (var source = entry.OpenImage())
            using (var staged = new FileStream(target,FileMode.CreateNew,FileAccess.Write,FileShare.None))
                source.CopyTo(staged);

            // Compute and carry the exact same privately staged PE bytes into both
            // metadata validation and the isolated ALC plan (no reopen at load).
            byte[] stagedBytes;
            using (var staged = new FileStream(target,FileMode.Open,FileAccess.Read,FileShare.Read))
            {
                if (staged.Length is <= 0 or > EmbeddedManifestReader.MaxImageBytes)
                    throw new InvalidDataException("Embedded shadow image is out of bounds.");
                stagedBytes = new byte[checked((int)staged.Length)];
                staged.ReadExactly(stagedBytes);
                if (staged.ReadByte() != -1) throw new InvalidDataException("Embedded shadow length changed.");
            }
            if (!StringComparer.Ordinal.Equals(Convert.ToHexString(SHA256.HashData(stagedBytes)),entry.Digest))
                throw new InvalidDataException("Embedded entry changed between discovery and staging.");
            using (var staged = new MemoryStream(stagedBytes,writable:false))
            {
                var embedded = EmbeddedManifestReader.Read(staged,manifest.EntryAssembly);
                if (embedded is null || !SameManifest(manifest,embedded))
                    throw new InvalidDataException("Embedded manifest changed between discovery and staging.");
            }
            var plan = EmbeddedAssemblyPlan.Create(new MemoryStream(stagedBytes,writable:false),
                dependencies,EmbeddedAssemblyPlan.ReadTrustedContracts(typeof(Plugin).Assembly));
            EmbeddedScopeSnapshot.VerifyUnchangedEntry(scope.EmbeddedRoot!,entry);
            return InstantiateEmbedded(new EmbeddedGeneration(scope,entry,plan),shadow);
        }
        catch { RetireShadow(shadow); throw; }
    }

    Prepared InstantiateEmbedded(EmbeddedGeneration generation,string shadow)
    {
        var (context,assembly) = generation.Plan.Instantiate();
        try
        {
            var manifest = generation.Entry.Manifest;
            var type = assembly.GetType(manifest.EntryType,throwOnError:true)!;
            if (!typeof(Plugin).IsAssignableFrom(type) || type.IsAbstract ||
                type.ContainsGenericParameters || type.GetConstructor(Type.EmptyTypes) is null)
                throw new InvalidDataException("Entry type must be a concrete SDK plugin with a public parameterless constructor.");
            if (!shadowContexts.TryGetValue(shadow,out var contexts)) shadowContexts[shadow]=contexts=new();
            contexts.Add(new WeakReference(context));
            return new Prepared(context,type,manifest,generation.Entry.Origin,shadow,generation);
        }
        catch { context.Unload(); throw; }
    }

    void ReloadEmbedded(string id,Loaded previous,EmbeddedGeneration embedded)
    {
        var selected = RequireUniqueMixedIdentity(id,embedded.Entry.Origin).Embedded
            ?? throw new InvalidDataException("Reloaded plugin changed its package layout.");
        if (!(selected.Entry.Manifest.Dependencies ?? []).SequenceEqual(previous.Dependencies,StringComparer.Ordinal))
            throw new InvalidDataException("Changing dependencies requires explicit unload/load.");
        var candidate = PrepareEmbedded(selected.Scope,selected.Entry,selected.Dependencies);
        bool activateAttempted = false;
        try
        {
            UnloadCore(id,true);
            activateAttempted = true;
            Activate(candidate);
        }
        catch (Exception failure)
        {
            if (!activateAttempted) candidate.Context.Unload();
            RetireShadow(candidate.Shadow);
            try
            {
                if (!plugins.ContainsKey(id)) Activate(InstantiateEmbedded(embedded,previous.Shadow));
            }
            catch (Exception rollback)
            {
                RetireShadow(previous.Shadow);
                throw new AggregateException("Embedded reload and old-code reactivation both failed",failure,rollback);
            }
            throw new InvalidOperationException("Embedded reload failed; previous code reactivated (state not restored)",failure);
        }
        RetireShadow(previous.Shadow);
    }
}
