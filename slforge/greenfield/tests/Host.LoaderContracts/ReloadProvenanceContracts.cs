using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Runtime.Loader;
using System.Security.Cryptography;
using System.Text.Json;
using SLForge.Host.Loader;
using SLForge.Host.Packages;
using static SLForge.Greenfield.Tests.Program;

namespace SLForge.Greenfield.Tests;

internal static class ReloadProvenanceContracts
{
    private const string SidecarId = "reload.origin";
    private const string MissingAtStartup = "reload.refused";
    private const string FlatId = "example.aim-counter";
    private const string FlatLeaf = "AimCounterPlugin.dll";
    private const string FlatType = "Example.AimCounterPlugin";
    private const string OtherFlatId = "example.unrelated";
    private const string SharedAssemblyRefusal = "A flat embedded plugin cannot declare shared assemblies.";
    private const string SidecarType = "RoundPostWitness";

    internal static void Run(ReadOnlySpan<string> args)
    {
        if (args.Length is not (9 or 13) ||
            args[..9] is not [string root, string sdk, string sdkHash, string sidecar, string sidecarHash,
                string flatA, string flatAHash, string flatB, string flatBHash] ||
            !Path.IsPathFullyQualified(root) || Path.Exists(root))
            throw new ArgumentException("Expected a fresh evidence root, pinned SDK, RoundPostWitness and two AimCounterPlugin images, with optional pinned same-ID and unrelated policy-refused flat images.");

        root = Path.GetFullPath(root);
        ReadPinned(sdk, sdkHash);
        sdk = Path.GetFullPath(sdk);
        var sdkAssembly = AssemblyLoadContext.Default.LoadFromAssemblyPath(sdk);
        var comparison = OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
        Require(sdkAssembly.GetName().Version == new Version(2, 0, 0, 0) &&
            sdkAssembly.GetName().Name == "SLForge.SDK" && sdkAssembly.Location.Equals(sdk, comparison), "Wrong SDK2 binding.");
        var contract = sdkAssembly.GetType("SLForge.SDK.Plugin.Plugin", throwOnError: true)!;
        var a = ReadPinned(sidecar, sidecarHash);
        var b = ReadPinned(flatA, flatAHash);
        var c = ReadPinned(flatB, flatBHash);
        Require(ModuleId(a) != ModuleId(b) && ModuleId(b) != ModuleId(c),
            "Need independently identifiable sidecar and embedded replacement bytes.");
        (byte[] SameId, byte[] OtherId)? refused = args.Length == 13
            ? (ReadPinned(args[9], args[10]), ReadPinned(args[11], args[12]))
            : null;
        Directory.CreateDirectory(root);
        CheckSidecar(Path.Combine(root, "sidecar"), contract, a, b);
        CheckEmbedded(Path.Combine(root, "embedded"), contract, b, c, refused);
        Console.WriteLine("PASS: configured reload pins fresh same-origin sidecar and embedded bytes without switching providers");
        if (refused.HasValue)
            Console.WriteLine("PASS: only a policy-refused embedded claim with the same validated ID blocks recapture");
    }

    private static void CheckSidecar(string root, Type contract, byte[] first, byte[] replacement)
    {
        var global = Scope(Path.Combine(root, "global"), embedded: false);
        var port = Scope(Path.Combine(root, "port"), embedded: false);
        string current = Path.Combine((string)global["plugins"], "active");
        string duplicate = Path.Combine((string)port["plugins"], "alternate");
        string refused = Path.Combine((string)global["plugins"], "refused");
        string neighbor = Path.Combine((string)global["plugins"], "neighbor");
        Sidecar(current, SidecarId, SidecarType, first);
        Sidecar(refused, MissingAtStartup, "MissingEntryType", first);
        Sidecar(neighbor, "reload.neighbor", SidecarType, first);
        var loader = NewLoader(out var binds);
        byte[] inventory = Inventory(global, port);
        var admission = ManagedPackageBatch.LoadConfiguredWithReload(inventory, contract, loader);
        inventory.AsSpan().Clear(); // Recapture owns the original startup inventory.
        try
        {
            Require(admission.Refusals.Count == 1 && admission.Refusals[0].Id == MissingAtStartup &&
                !HasActive(loader, MissingAtStartup), "Expected one startup rejection.");
            var old = Active(loader, SidecarId);
            var unaffected = Active(loader, "reload.neighbor");
            int activeBinds = binds.Count;
            Require(old.Instance.Module == ModuleId(first), "Initial sidecar bytes differ.");
            Sidecar(refused, MissingAtStartup, SidecarType, first);
            Expect<InvalidOperationException>(() => admission.Recapture(MissingAtStartup), "no admitted package origin");
            Expect<InvalidOperationException>(() => admission.Recapture(SidecarId.ToUpperInvariant()), "no admitted package origin");
            Expect<InvalidOperationException>(() => admission.Recapture(current), "no admitted package origin");

            // A well-formed alternate claim still counts when it has no usable DLL.
            Sidecar(duplicate, SidecarId, SidecarType);
            Expect<InvalidDataException>(() => admission.Recapture(SidecarId), "ambiguous");
            Sidecar(duplicate, SidecarId, SidecarType, first);
            Sidecar(current, "reload.moved", SidecarType, first);
            Expect<InvalidDataException>(() => admission.Recapture(SidecarId), "relocated");
            Sidecar(duplicate, "reload.alternate", SidecarType, first);
            Sidecar(current, SidecarId, SidecarType);
            File.WriteAllText(Path.Combine(current, "plugin.json"),
                """{"id":"reload.origin","Id":"reload.origin","apiVersion":2,"entryAssembly":"Entry.dll","entryType":"RoundPostWitness"}""");
            Expect<InvalidDataException>(() => admission.Recapture(SidecarId), "Duplicate sidecar manifest field");
            Require(Active(loader, SidecarId) == old && binds.Count == activeBinds && old.Instance.Retires == 0,
                "A refused recapture touched the live sidecar.");

            Sidecar(current, SidecarId, FlatType, replacement);
            var source = admission.Recapture(SidecarId);
            Require(Active(loader, SidecarId) == old && binds.Count == activeBinds, "Recapture activated a sidecar.");
            // Restore coherent A on disk after recapture; the returned source must still select B.
            Sidecar(current, SidecarId, SidecarType, first);
            loader.Reload(SidecarId, source);
            CheckReplacement(loader, SidecarId, old, replacement, FlatType);
            Require(binds.Count == activeBinds + 1 && Active(loader, "reload.neighbor") == unaffected && unaffected.Instance.Retires == 0,
                "An unrelated generation was activated or retired.");
        }
        finally { loader.StopAll(); }
    }

    private static void CheckEmbedded(string root, Type contract, byte[] first, byte[] replacement,
        (byte[] SameId, byte[] OtherId)? refused)
    {
        var global = Scope(Path.Combine(root, "global"), embedded: true);
        var port = Scope(Path.Combine(root, "port"), embedded: true);
        string current = Path.Combine((string)global["embeddedRoot"], "Plugins", FlatLeaf);
        string alternate = Path.Combine((string)port["embeddedRoot"], "Plugins", FlatLeaf);
        string sidecar = Path.Combine((string)port["plugins"], "alternate");
        File.WriteAllBytes(current, first);
        if (refused is { } startupControl) File.WriteAllBytes(alternate, startupControl.SameId);
        var loader = NewLoader(out var binds);
        var admission = ManagedPackageBatch.LoadConfiguredWithReload(Inventory(global, port), contract, loader);
        try
        {
            if (refused.HasValue)
            {
                var startupRefusal = admission.Refusals.Single();
                Require(startupRefusal.Id is null && startupRefusal.Origin == alternate &&
                    startupRefusal.Reason == SharedAssemblyRefusal, "Embedded startup reporting changed.");
            }
            else Require(admission.Refusals.Count == 0, "Embedded startup refused a pinned witness.");
            var old = Active(loader, FlatId);
            Require(old.Instance.Module == ModuleId(first), "Initial flat bytes differ.");
            int activeBinds = binds.Count;

            if (refused is { } controls)
            {
                string alternateScope = (string)port["embeddedRoot"];
                CheckFlatDiscoveryRefusal(alternateScope, alternate, FlatId);
                Expect<InvalidDataException>(() => admission.Recapture(FlatId), "ambiguous");
                File.WriteAllBytes(alternate, controls.OtherId);
                CheckFlatDiscoveryRefusal(alternateScope, alternate, OtherFlatId);
                _ = admission.Recapture(FlatId);
                File.WriteAllBytes(alternate, [0x00]);
                CheckFlatDiscoveryRefusal(alternateScope, alternate, null);
                _ = admission.Recapture(FlatId);
                Require(Active(loader, FlatId) == old && binds.Count == activeBinds && old.Instance.Retires == 0,
                    "Identity refusal or control recapture touched the live embedded package.");
            }

            Sidecar(sidecar, FlatId, FlatType);
            Expect<InvalidDataException>(() => admission.Recapture(FlatId), "ambiguous");
            Sidecar(sidecar, "reload.alternate", FlatType);
            File.WriteAllBytes(alternate, first);
            // The alternate has the same recognized ID and exact leaf, but the wrong approved root.
            File.WriteAllBytes(current, [0x00]);
            Expect<InvalidDataException>(() => admission.Recapture(FlatId), "relocated");
            File.WriteAllBytes(alternate, [0x00]);
            Expect<InvalidDataException>(() => admission.Recapture(FlatId), "Approved package origin");
            Require(Active(loader, FlatId) == old && binds.Count == activeBinds && old.Instance.Retires == 0,
                "A refused recapture touched the live embedded package.");

            File.WriteAllBytes(current, replacement);
            var source = admission.Recapture(FlatId);
            Require(Active(loader, FlatId) == old && binds.Count == activeBinds, "Recapture activated an embedded package.");
            // The flat source must likewise use its captured image rather than reopen the leaf.
            File.WriteAllBytes(current, first);
            loader.Reload(FlatId, source);
            CheckReplacement(loader, FlatId, old, replacement, FlatType);
            Require(binds.Count == activeBinds + 1, "An unrelated embedded generation was bound.");
        }
        finally { loader.StopAll(); }
    }

    private static void CheckFlatDiscoveryRefusal(string scope, string path, string? id)
    {
        var snapshot = SLForge.PackageModel.EmbeddedScopeSnapshot.Capture(scope);
        var refusal = snapshot.Rejected.Single();
        Require(snapshot.Plugins.Count == 0 && refusal.Path == path && refusal.ValidatedPluginId == id &&
            (id is null || refusal.Reason == SharedAssemblyRefusal), "Wrong strict manifest refusal control.");
    }

    private static void CheckReplacement(PluginManager<Probe> loader, string id, ActivePlugin<Probe> old,
        byte[] replacement, string entryType)
    {
        var current = Active(loader, id);
        Require(!ReferenceEquals(current.Owner, old.Owner) && current.Owner.Number > old.Owner.Number &&
            old.Instance.Retires == 1 && current.Instance.Retires == 0 &&
            current.Instance.Module == ModuleId(replacement) && current.Instance.EntryType == entryType &&
            !ReferenceEquals(current.Instance.Context, old.Instance.Context),
            "Reload did not apply fresh pinned bytes in a fresh collectible context.");
    }

    private static PluginManager<Probe> NewLoader(out List<Probe> binds)
    {
        var observations = new List<Probe>();
        binds = observations;
        return new PluginManager<Probe>((_, entry) =>
        {
            var probe = new Probe(entry);
            observations.Add(probe);
            return probe;
        });
    }

    private sealed class Probe(Type entry) : IPluginSession<Probe>
    {
        public Guid Module { get; } = entry.Assembly.ManifestModule.ModuleVersionId;
        public string EntryType { get; } = entry.FullName!;
        public AssemblyLoadContext Context { get; } = AssemblyLoadContext.GetLoadContext(entry.Assembly)!;
        public int Retires { get; private set; }
        public bool IsRetired => Retires == 1;
        public Probe Enable()
        {
            Require(Context.IsCollectible, "Expected a collectible entry context.");
            return this;
        }
        public void Retire() => Retires++;
    }

    private static ActivePlugin<Probe> Active(PluginManager<Probe> loader, string id)
    {
        using var active = loader.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
            if (active[i].Owner.Id == id) return active[i];
        throw new InvalidDataException($"Missing active plugin '{id}'.");
    }

    private static bool HasActive(PluginManager<Probe> loader, string id)
    {
        using var active = loader.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
            if (active[i].Owner.Id == id) return true;
        return false;
    }

    private static Dictionary<string, object> Scope(string root, bool embedded)
    {
        var scope = new Dictionary<string, object>
        {
            ["plugins"] = Directory.CreateDirectory(Path.Combine(root, "sidecars")).FullName,
            ["configs"] = Directory.CreateDirectory(Path.Combine(root, "configs")).FullName,
            ["data"] = Directory.CreateDirectory(Path.Combine(root, "data")).FullName,
            ["dependencies"] = Array.Empty<string>()
        };
        if (embedded)
        {
            string flat = Path.Combine(root, "flat");
            Directory.CreateDirectory(Path.Combine(flat, "Plugins"));
            scope["embeddedRoot"] = flat;
        }
        return scope;
    }

    private static byte[] Inventory(params Dictionary<string, object>[] scopes) =>
        JsonSerializer.SerializeToUtf8Bytes(scopes);

    private static void Sidecar(string directory, string id, string entryType, byte[]? image = null)
    {
        Directory.CreateDirectory(directory);
        File.WriteAllBytes(Path.Combine(directory, "plugin.json"),
            JsonSerializer.SerializeToUtf8Bytes(new { id, apiVersion = 2, entryAssembly = "Entry.dll", entryType }));
        if (image is not null) File.WriteAllBytes(Path.Combine(directory, "Entry.dll"), image);
    }

    private static byte[] ReadPinned(string path, string digest)
    {
        if (!Path.IsPathFullyQualified(path) || digest.Length != 64 || !digest.All(Uri.IsHexDigit) ||
            new FileInfo(path).Length is <= 0 or > 128 * 1024 * 1024)
            throw new ArgumentException("Expected a bounded absolute file and pinned SHA-256.");
        var bytes = File.ReadAllBytes(path);
        Require(Convert.ToHexString(SHA256.HashData(bytes)).Equals(digest, StringComparison.OrdinalIgnoreCase),
            "Pinned fixture bytes differ.");
        return bytes;
    }

    private static Guid ModuleId(byte[] image)
    {
        using var pe = new PEReader(new MemoryStream(image, writable: false));
        var metadata = pe.GetMetadataReader();
        return metadata.GetGuid(metadata.GetModuleDefinition().Mvid);
    }

    private static void Expect<T>(Action action, string reason) where T : Exception
    {
        try { action(); }
        catch (Exception error) when (error is T && error.Message.Contains(reason, StringComparison.Ordinal)) { return; }
        throw new InvalidDataException("Expected recapture refusal: " + reason);
    }
}
