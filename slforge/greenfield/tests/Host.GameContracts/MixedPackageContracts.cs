using System.Security.Cryptography;
using System.Text.Json;
using SLForge.Host.Game;
using SLForge.Host.Packages;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static class MixedPackageContracts
{
    private const string AimId = "example.aim-counter";
    private const string AimLeaf = "AimCounterPlugin.dll";
    private const string AimType = "Example.AimCounterPlugin";
    private const string AdsLeaf = "ManagedArchitectureTrace.AdsProbes.dll";

    internal static void Run(string[] args)
    {
        if (args is not ["--mixed-packages", string root, string aimDll, string aimHash, string adsDll, string adsHash] ||
            !new[] { root, aimDll, adsDll }.All(Path.IsPathFullyQualified) || Directory.Exists(root) || File.Exists(root))
            throw new ArgumentException("Expected a fresh absolute scope and two pinned fixture DLLs.");
        byte[] aim = ReadPinned(aimDll, aimHash);
        byte[] ads = ReadPinned(adsDll, adsHash);
        Directory.CreateDirectory(root);

        string on = Scope("enabled");
        Flat(on, AimLeaf, aim);
        Sidecar(on, "consumer", "external.consumer", AdsLeaf, "AdsIdleProbe", ads, AimId);
        Sidecar(on, "neighbor", "external.neighbor", AdsLeaf, "AdsIdleProbe", ads);
        Sidecar(on, "bad", "external.missing-type", AdsLeaf, "NoSuchEntry", ads);
        string blocked = Sidecar(on, "late", "external.needs-failed", AdsLeaf, "AdsIdleProbe", ads, "external.missing-type");
        Sidecar(on, "cycle", "external.cycle", AdsLeaf, "AdsIdleProbe", ads, "external.cycle");
        Sidecar(on, "absent", "external.missing-edge", AdsLeaf, "AdsIdleProbe", ads, "never.declared");
        string changing = Sidecar(on, "changed", "external.changed", AdsLeaf, "AdsIdleProbe", ads);
        string changedManifest = Sidecar(on, "changed-manifest", "external.changed-manifest", AdsLeaf, "AdsIdleProbe", ads);
        Check(on, embedded: true, [AimId, "external.consumer", "external.neighbor"],
            new Dictionary<string, string> {
                ["external.missing-type"] = "NoSuchEntry", ["external.needs-failed"] = "was not activated",
                ["external.cycle"] = "Cyclic", ["external.missing-edge"] = "Missing or rejected",
                ["external.changed"] = $"Pinned bytes differ for '{AdsLeaf}'",
                ["external.changed-manifest"] = "Pinned bytes differ for 'plugin.json'"
            }, () =>
            {
                string staged = Path.Combine(changing, AdsLeaf);
                Require(File.ReadAllBytes(staged).AsSpan().SequenceEqual(ads), "Only the private staged DLL may be replaced.");
                File.WriteAllBytes(staged, aim);
                // Keep the manifest valid and its ID unchanged; the captured bytes must still govern admission.
                File.AppendAllText(Path.Combine(changedManifest, "plugin.json"), "\n");
                File.WriteAllBytes(Path.Combine(changedManifest, AdsLeaf), aim);
                // Failed provider must refuse this dependent before the pinned Open would detect changed bytes.
                string dependent = Path.Combine(blocked, AdsLeaf);
                Require(File.ReadAllBytes(dependent).AsSpan().SequenceEqual(ads), "Only the private staged dependent may be replaced.");
                File.WriteAllBytes(dependent, aim);
            });

        string nested = Scope("reentrant");
        string nestedChanged = Sidecar(nested, "changed", "external.busy-changed", AdsLeaf, "AdsIdleProbe", ads);
        Sidecar(nested, "provider", "external.busy-provider", AdsLeaf, "AdsIdleProbe", ads);
        string nestedBlocked = Sidecar(nested, "dependent", "external.busy-dependent", AdsLeaf, "AdsIdleProbe", ads,
            "external.busy-provider");
        CheckReentrant(nested, () =>
        {
            foreach (string package in new[] { nestedChanged, nestedBlocked })
            {
                string staged = Path.Combine(package, AdsLeaf);
                Require(File.ReadAllBytes(staged).AsSpan().SequenceEqual(ads), "Only a private staged DLL may be replaced.");
                File.WriteAllBytes(staged, aim);
            }
        });

        string dup = Scope("duplicate");
        Flat(dup, AimLeaf, aim);
        Sidecar(dup, "duplicate-sidecar", AimId, AdsLeaf, "AdsIdleProbe", null);
        Sidecar(dup, "healthy", "external.neighbor", AdsLeaf, "AdsIdleProbe", ads);
        Check(dup, true, ["external.neighbor"], new Dictionary<string, string> { [AimId] = "Duplicate plugin ID" }, duplicateOrigins: 2);

        string dual = Scope("dual");
        Sidecar(dual, "matching", AimId, AimLeaf, AimType, aim);
        Sidecar(dual, "mismatch", "external.disagrees", AimLeaf, AimType, aim);
        Check(dual, true, [AimId], new Dictionary<string, string> { ["external.disagrees"] = "conflicting embedded manifest" });

        string off = Scope("disabled");
        Flat(off, AimLeaf, aim);
        WriteNew(Path.Combine(off, "Dependencies"), [0x11]);
        Sidecar(off, "legacy", "external.alias", AimLeaf, AimType, aim);
        Check(off, false, ["external.alias"], new Dictionary<string, string>());

        string Scope(string name)
        {
            string path = Path.Combine(root, name);
            Directory.CreateDirectory(Path.Combine(path, "Plugins"));
            return path;
        }
    }

    private static void Check(string scope, bool embedded, string[] expected, Dictionary<string, string> errors,
        Action? betweenCaptureAndLoad = null, int duplicateOrigins = 0)
    {
        var host = new GameHost(ManagedNotificationSession.Bind, static (_,_,_) => { }, static (_,_,_) => { });
        var batch = ManagedPackageBatch.Capture(scope, embedded, typeof(Plugin));
        betweenCaptureAndLoad?.Invoke();
        var refusals = batch.LoadAvailable(host.Plugins);
        var ids = ReadIds(host);
        try
        {
            Require(ids.SequenceEqual(expected.Order(StringComparer.Ordinal)), "Unexpected surviving plugins in " + scope);
            Require(refusals.Count == errors.Count + Math.Max(0, duplicateOrigins - 1), "Incorrect refusal count in " + scope);
            foreach (var refusal in refusals)
                Require(refusal.Id is not null && errors.TryGetValue(refusal.Id, out var reason) &&
                        refusal.Reason.Contains(reason, StringComparison.OrdinalIgnoreCase), $"Unexpected refusal {refusal.Id}: {refusal.Reason}");
            if (duplicateOrigins > 0) Require(refusals.Where(r => r.Id == AimId).Select(r => r.Origin).Distinct().Count() == duplicateOrigins,
                "A duplicate was not attributed to every source.");
            if (ids.Contains("external.consumer"))
            {
                try { host.Plugins.Unload(AimId); throw new Exception("A real package lost its provider."); }
                catch (InvalidOperationException failure) when (failure.Message.Contains("external.consumer", StringComparison.Ordinal)) { }
            }
        }
        finally
        {
            foreach (string id in ids.OrderBy(id => id == "external.consumer" ? 0 : 1)) host.Plugins.Unload(id);
        }
        Require(ReadIds(host).Length == 0, "A loaded package was not retired.");
        Console.WriteLine($"PASS: {Path.GetFileName(scope)} active={ids.Length} refused={refusals.Count}");
    }

    private static void CheckReentrant(string scope, Action betweenCaptureAndLoad)
    {
        int bindCalls = 0;
        var host = new GameHost((_, _) =>
        {
            bindCalls++;
            throw new InvalidOperationException("Reentrant discovery must never bind a plugin.");
        }, static (_,_,_) => { }, static (_,_,_) => { });
        var batch = ManagedPackageBatch.Capture(scope, false, typeof(Plugin));
        betweenCaptureAndLoad();

        using (var outer = host.Plugins.EnterCallbacks())
        {
            var refusals = batch.LoadAvailable(host.Plugins);
            Require(refusals.Select(refusal => refusal.Id).SequenceEqual(
                ["external.busy-changed", "external.busy-provider", "external.busy-dependent"]),
                "Reentrant package refusal order changed.");
            Require(refusals[0].Reason.Contains("Pinned bytes differ", StringComparison.Ordinal) &&
                refusals[1].Reason == "Lifecycle changes require the idle owner thread." &&
                refusals[2].Reason == "Required plugin 'external.busy-provider' was not activated.",
                "Package qualification must retain precedence over idle-owner refusal.");
            Require(bindCalls == 0 && outer.Count == 0,
                "Reentrant discovery activated a package or invalidated the outer callback scope.");
        }
        Require(ReadIds(host).Length == 0, "A reentrant discovery package survived refusal.");
        Console.WriteLine("PASS: reentrant package diagnostics and no activation");
    }

    private static string[] ReadIds(GameHost host)
    {
        using var active = host.Plugins.EnterCallbacks();
        var ids = new string[active.Count];
        for (int i = 0; i < ids.Length; i++)
        {
            ids[i] = active[i].Owner.Id;
            Require(active[i].Instance.Id == ids[i], "The SDK instance ID disagrees with the package.");
        }
        return ids;
    }

    private static string Sidecar(string scope, string folder, string id, string file, string type, byte[]? image, params string[] dependencies)
    {
        string directory = Directory.CreateDirectory(Path.Combine(scope, "Plugins", folder)).FullName;
        WriteNew(Path.Combine(directory, "plugin.json"), JsonSerializer.SerializeToUtf8Bytes(
            new { id, apiVersion = 1, entryAssembly = file, entryType = type, dependencies }));
        if (image is not null) WriteNew(Path.Combine(directory, file), image);
        return directory;
    }

    private static void Flat(string scope, string leaf, byte[] image) => WriteNew(Path.Combine(scope, "Plugins", leaf), image);
    internal static void WriteNew(string path, byte[] bytes)
    {
        using var file = new FileStream(path, FileMode.CreateNew, FileAccess.Write);
        file.Write(bytes);
    }

    internal static byte[] ReadPinned(string path, string digest)
    {
        using var file = File.OpenRead(path);
        Require(file.Length is > 0 and < 2 * 1024 * 1024, "Fixture size outside the expected range.");
        byte[] bytes = new byte[checked((int)file.Length)];
        file.ReadExactly(bytes);
        Require(file.ReadByte() == -1 && Convert.ToHexString(SHA256.HashData(bytes)).Equals(digest, StringComparison.OrdinalIgnoreCase),
            "Fixture digest mismatch.");
        return bytes;
    }

    private static void Require(bool pass, string message)
    {
        if (!pass) throw new InvalidDataException(message);
    }
}
