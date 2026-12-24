using System.Runtime.Loader;
using System.Text.Json;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.Host.Packages;
using SLForge.SDK.Plugin;

namespace SLForge.Tests.GeneratedPluginHostWitness;

/// <summary>
/// Q-DX-07 preparation: load one extracted generated plugin through the real host
/// loader and managed session, then exercise managed reload and unload. This does
/// not launch the game, call native game callbacks, or check NextGen registration.
/// </summary>
internal static class Program
{
    private static int Main(string[] args)
    {
        try
        {
            Run(Parse(args));
            return 0;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"QDX07_HOST_WITNESS_FAILED: {error.GetType().Name}: {error.Message}");
            return 1;
        }
    }

    private static void Run(WitnessOptions options)
    {
        WitnessManifest manifest = ReadManifest(options.PackageDirectory);
        string storageRoot = Path.Combine(Path.GetTempPath(), "slforge-qdx07-storage-" + Guid.NewGuid().ToString("N"));
        string configuration = Directory.CreateDirectory(Path.Combine(storageRoot, "config")).FullName;
        string data = Directory.CreateDirectory(Path.Combine(storageRoot, "data")).FullName;

        PluginImageSource Capture() =>
            SidecarPackages.CaptureStandalone(options.PackageDirectory, options.ManifestSha256,
                options.EntrySha256, typeof(Plugin)) with
            {
                Storage = new PluginStorage(configuration, data)
            };

        var failures = new List<Exception>();
        // Registration seam: once the supported NextGen registration API lands in DX,
        // compose it with ManagedNotificationSession.Bind here and assert that the
        // generated plugin's production registration is active for this generation.
        // Do not substitute reflection or an invented lifecycle API.
        var host = new GameHost(ManagedNotificationSession.Bind,
            static (_, _, _) => { }, (_, _, error) => failures.Add(error));

        host.Plugins.Load(manifest.Id, Capture());
        ActivePlugin<Plugin> first = Observe(host, manifest.Id, expectedActiveCount: 1);
        Require(first.Owner.Number > 0, "first generation has no positive number");
        Require(first.Instance.Id == manifest.Id, "host did not assign the manifest ID before enable");
        Require(first.Instance.GetType().FullName == manifest.EntryType,
            "loaded instance type differs from the manifest entryType");
        Require(first.Instance.GetType().Assembly.GetName().Name ==
                Path.GetFileNameWithoutExtension(manifest.EntryAssembly),
            "entry assembly differs from the manifest entryAssembly");
        Require(first.Instance.ConfigurationDirectory == configuration && first.Instance.DataDirectory == data,
            "host did not expose the package storage directories");
        Require(!first.Instance.LifetimeToken.IsCancellationRequested, "first generation lifetime is already cancelled");
        Require(host.Plugins.HasPendingRetirements == false, "first load left a pending retirement");
        Require(failures.Count == 0, "first load reported a host failure");
        AssemblyLoadContext firstContext =
            AssemblyLoadContext.GetLoadContext(first.Instance.GetType().Assembly) ??
            throw new InvalidOperationException("entry assembly has no load context");
        Require(firstContext.IsCollectible && !ReferenceEquals(firstContext, AssemblyLoadContext.Default),
            "generated plugin was not isolated in a collectible load context");

        long firstGeneration = first.Owner.Number;
        Plugin firstInstance = first.Instance;
        host.Plugins.Reload(manifest.Id, Capture());
        ActivePlugin<Plugin> reloaded = Observe(host, manifest.Id, expectedActiveCount: 1);
        Require(reloaded.Owner.Number > firstGeneration, "reload did not create a newer generation");
        Require(!ReferenceEquals(reloaded.Instance, firstInstance), "reload reused the old plugin instance");
        Require(firstInstance.LifetimeToken.IsCancellationRequested, "reload did not cancel the old generation lifetime");
        Require(!reloaded.Instance.LifetimeToken.IsCancellationRequested, "reloaded generation lifetime is cancelled");
        Require(reloaded.Instance.Id == manifest.Id, "reloaded instance has the wrong ID");
        Require(reloaded.Instance.GetType().FullName == manifest.EntryType,
            "reloaded instance type differs from the manifest entryType");
        Require(host.Plugins.HasPendingRetirements == false, "reload left a pending retirement");
        Require(failures.Count == 0, "reload reported a host failure");

        Plugin reloadedInstance = reloaded.Instance;
        host.Plugins.Unload(manifest.Id);
        Require(reloadedInstance.LifetimeToken.IsCancellationRequested, "unload did not cancel the generation lifetime");
        RequireActiveCount(host, 0, "unload left an active generation");
        Require(host.Plugins.HasPendingRetirements == false, "unload left a pending retirement");
        Require(failures.Count == 0, "unload reported a host failure");

        Console.WriteLine(
            $"QDX07_HOST_WITNESS_OK id={manifest.Id} entryType={manifest.EntryType} " +
            $"assembly={manifest.EntryAssembly} generation={firstGeneration}->{reloaded.Owner.Number} " +
            $"activeAfterUnload=0");
    }

    private static ActivePlugin<Plugin> Observe(GameHost host, string id, int expectedActiveCount)
    {
        RequireActiveCount(host, expectedActiveCount, "unexpected active roster size");
        using var roster = host.Plugins.EnterCallbacks();
        for (int i = 0; i < roster.Count; i++)
        {
            ActivePlugin<Plugin> candidate = roster[i];
            if (candidate.Owner.Id == id)
                return candidate;
        }
        throw new InvalidOperationException($"Plugin '{id}' is not active.");
    }

    private static void RequireActiveCount(GameHost host, int expected, string failure)
    {
        using var roster = host.Plugins.EnterCallbacks();
        Require(roster.Count == expected, $"{failure}: expected {expected}, found {roster.Count}");
    }

    private static WitnessManifest ReadManifest(string packageDirectory)
    {
        string path = Path.Combine(packageDirectory, "plugin.json");
        using FileStream stream = File.OpenRead(path);
        using JsonDocument document = JsonDocument.Parse(stream);
        JsonElement root = document.RootElement;
        string id = StringField(root, "id");
        string entryAssembly = StringField(root, "entryAssembly");
        string entryType = StringField(root, "entryType");
        if (id.Length == 0 || entryAssembly.Length == 0 || entryType.Length == 0)
            throw new InvalidDataException("The extracted package manifest is missing its required identity fields.");
        return new WitnessManifest(id, entryAssembly, entryType);
    }

    private static string StringField(JsonElement root, string name) =>
        root.ValueKind == JsonValueKind.Object && root.TryGetProperty(name, out JsonElement value) &&
        value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? string.Empty
            : string.Empty;

    private static WitnessOptions Parse(string[] args)
    {
        if (args.Length != 6)
            throw new ArgumentException(
                "Usage: GeneratedPluginHostWitness --package <absolute-directory> " +
                "--manifest-sha256 <64-hex> --entry-sha256 <64-hex>");
        string? package = null, manifestSha256 = null, entrySha256 = null;
        for (int i = 0; i < args.Length; i += 2)
        {
            switch (args[i])
            {
                case "--package": package = args[i + 1]; break;
                case "--manifest-sha256": manifestSha256 = args[i + 1]; break;
                case "--entry-sha256": entrySha256 = args[i + 1]; break;
                default: throw new ArgumentException($"Unknown argument '{args[i]}'.");
            }
        }
        if (package is null || !Path.IsPathFullyQualified(package) || !Directory.Exists(package))
            throw new ArgumentException("The package argument must be an existing absolute directory.");
        RequireHash(manifestSha256, "--manifest-sha256");
        RequireHash(entrySha256, "--entry-sha256");
        return new WitnessOptions(Path.GetFullPath(package), manifestSha256!, entrySha256!);
    }

    private static void RequireHash(string? value, string name)
    {
        if (value is not { Length: 64 } || !value.All(Uri.IsHexDigit))
            throw new ArgumentException($"{name} must be a complete SHA-256 digest.");
    }

    private static void Require(bool condition, string failure)
    {
        if (!condition) throw new InvalidOperationException(failure);
    }

    private sealed record WitnessOptions(string PackageDirectory, string ManifestSha256, string EntrySha256);

    private sealed record WitnessManifest(string Id, string EntryAssembly, string EntryType);
}
