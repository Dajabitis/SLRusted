using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text.Json;
using SLForge.Greenfield.Game;
using SLForge.Host.Game;
using SLForge.Host.Packages;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class SharedContractTests
{
    internal static void Run(string root, string fixture, string contract)
    {
        if (Directory.Exists(root)) throw new InvalidOperationException("Expected a fresh evidence root.");
        Directory.CreateDirectory(root);
        string plugins = Directory.CreateDirectory(Path.Combine(root, "Plugins")).FullName;
        string dependencies = Directory.CreateDirectory(Path.Combine(root, "Dependencies")).FullName;
        string configs = Directory.CreateDirectory(Path.Combine(root, "Configs")).FullName;
        string data = Directory.CreateDirectory(Path.Combine(root, "Data")).FullName;
        string leaf = Path.GetFileName(contract);
        File.Copy(contract, Path.Combine(dependencies, leaf));
        // A pinned shared contract whose bytes equal an assembly already loaded by
        // a non-collectible host context must reuse that assembly instance. A
        // byte-identical second copy would split CLR Type identity between the host
        // and the plugin (the Q-05 registration service is exchanged across it).
        var hostNextGen = typeof(SLForge.NextGen.Runtime.Hosting.INextGenPluginRegistration).Assembly;
        var hostContracts = typeof(SLForge.NextGen.Contracts.BeforeDamageArgs).Assembly;
        string hostSharedDirectory = Path.GetDirectoryName(hostNextGen.Location)!;
        PackageFiles OpenHost() => new DirectoryFiles(hostSharedDirectory);
        var hostPins = SharedContracts.Capture(OpenHost, OpenHost(), [],
            ["SLForge.NextGen.Runtime.dll", "SLForge.NextGen.Contracts.dll"]);
        var hostPlatform = SLForge.PackageModel.EmbeddedAssemblyPlan.ReadTrustedContracts(typeof(Plugin).Assembly);
        var hostBound = SharedContracts.Bind(typeof(Plugin).Assembly, hostPlatform, hostPins);
        if (!ReferenceEquals(hostBound[hostNextGen.GetName().Name!].Loaded, hostNextGen) ||
            !ReferenceEquals(hostBound[hostContracts.GetName().Name!].Loaded, hostContracts))
            throw new InvalidOperationException("A byte-identical host-loaded shared contract was not reused; host and plugin Type identity would diverge.");
        Stage("provider", "Provider", []);
        Stage("consumer", "Consumer", ["provider"]);
        var scopes = JsonSerializer.SerializeToUtf8Bytes(new[] { new { plugins, dependencies = new[] { dependencies }, configs, data } });
        var registry = new ManagedServiceRegistry();
        var host = new GameHost((owner, type) => ManagedNotificationSession.Bind(owner, type, null, null, registry),
            (_, _, _) => { }, (_, _, error) => throw error);
        const nint token = 702;
        var costs = new NativePluginCost();
        var owner = ManagedEventOwner.BeginStart(token, host, costs);
        try
        {
            var (refused, recapture) = ManagedPackageBatch.LoadConfiguredWithReload(scopes, typeof(Plugin), host.Plugins);
            if (refused.Count != 0) throw new InvalidOperationException(string.Join("\n", refused));
            owner.CompleteStart(recapture);
            if (owner.BindCosts(1, &DiscardCost) != GameOwnerStatus.Ok)
                throw new InvalidOperationException("Could not bind owner cost lifetime.");
            using (var active = host.Plugins.EnterCallbacks())
            {
                if (active.Count != 2) throw new InvalidOperationException("Expected provider and consumer ALCs.");
                var provider = active[1].Instance;
                var shared = provider.GetType().GetInterfaces().Single(type => type.Name == "IWeatherService");
                if (System.Runtime.Loader.AssemblyLoadContext.GetLoadContext(shared.Assembly)?.IsCollectible != false)
                    throw new InvalidOperationException("Contract identity is not in the shared lifetime context.");
            }
            Expect(PluginLifecycle.ChangeActivePlugin(token, "provider"u8, reload: true), PluginLifecycleResult.Unchanged);
            Expect(PluginLifecycle.ChangeActivePlugin(token, [0xff], reload: false), PluginLifecycleResult.InvalidPluginId);
            Expect(PluginLifecycle.ChangeActivePlugin(token + 1, "provider"u8, reload: true), PluginLifecycleResult.UnknownOwner);
            Expect(PluginLifecycle.ChangeActivePlugin(token, "consumer"u8, reload: false), PluginLifecycleResult.Ok);
            long first;
            using (var active = host.Plugins.EnterCallbacks()) first = active[0].Owner.Number;
            Expect(PluginLifecycle.ChangeActivePlugin(token, "provider"u8, reload: true), PluginLifecycleResult.Ok);
            using (var active = host.Plugins.EnterCallbacks())
                if (active.Count != 1 || active[0].Owner.Number <= first)
                    throw new InvalidOperationException("Reload did not admit a fresh generation.");
            Expect(PluginLifecycle.ChangeActivePlugin(token, "provider"u8, reload: false), PluginLifecycleResult.Ok);
            Expect(PluginLifecycle.ChangeActivePlugin(token, "provider"u8, reload: false), PluginLifecycleResult.NotActive);
            // Same CLR identity with changed bytes must not replace the process-lifetime contract.
            using (var changed = new FileStream(Path.Combine(dependencies, leaf), FileMode.Append)) changed.WriteByte(0);
            var conflicts = ManagedPackageBatch.CaptureConfigured(scopes, typeof(Plugin)).LoadAvailable(host.Plugins);
            if (!conflicts.Any(refusal => refusal.Id == "provider" && refusal.Reason.Contains("Conflicting shared contract")))
                throw new InvalidOperationException("Changed shared contract bytes were admitted.");

            string privateRoot = Directory.CreateDirectory(Path.Combine(root, "PrivatePlugins")).FullName;
            string package = Directory.CreateDirectory(Path.Combine(privateRoot, "provider")).FullName;
            string entry = Path.GetFileName(fixture);
            File.Copy(fixture, Path.Combine(package, entry));
            File.Copy(contract, Path.Combine(package, leaf));
            File.WriteAllText(Path.Combine(package, Path.GetFileNameWithoutExtension(entry) + ".deps.json"), "{}");
            File.WriteAllBytes(Path.Combine(package, "plugin.json"), JsonSerializer.SerializeToUtf8Bytes(new
            {
                id = "private-provider", apiVersion = 2, entryAssembly = entry, entryType = "SharedContractFixture.Provider"
            }));
            var privateScopes = JsonSerializer.SerializeToUtf8Bytes(new[]
            {
                new { plugins = privateRoot, dependencies = Array.Empty<string>(), configs, data }
            });
            var privatePackage = ManagedPackageBatch.CaptureConfigured(privateScopes, typeof(Plugin));
            var privateRefusals = privatePackage.LoadAvailable(host.Plugins);
            if (privateRefusals.Count != 0) throw new InvalidOperationException(string.Join("\n", privateRefusals));
            using (var active = host.Plugins.EnterCallbacks())
            {
                var provider = active[0].Instance;
                var local = provider.GetType().GetInterfaces().Single(type => type.Name == "IWeatherService");
                if (System.Runtime.Loader.AssemblyLoadContext.GetLoadContext(local.Assembly)?.IsCollectible != true)
                    throw new InvalidOperationException("A private contract was loaded into the process-lifetime context.");
            }
            host.Plugins.Unload("private-provider");
            var pinned = ManagedPackageBatch.CaptureConfigured(privateScopes, typeof(Plugin));
            using (var changed = new FileStream(Path.Combine(package, leaf), FileMode.Append)) changed.WriteByte(0);
            var drift = pinned.LoadAvailable(host.Plugins);
            if (!drift.Any(refusal => refusal.Id == "private-provider" && refusal.Reason.Contains("Pinned bytes differ")))
                throw new InvalidOperationException("A changed private dependency entered the pinned package.");
        }
        finally
        {
            owner.AbortStart();
            if (ManagedEventOwner.StopHost(token) != GameOwnerStatus.Ok)
                throw new InvalidOperationException("Managed lifecycle owner did not retire.");
        }
        Console.WriteLine("PASS: shared and private sidecar closure, managed reload/unload and immutable contracts");

        void Stage(string id, string type, string[] required)
        {
            string directory = Directory.CreateDirectory(Path.Combine(plugins, id)).FullName;
            string entryAssembly = Path.GetFileName(fixture);
            File.Copy(fixture, Path.Combine(directory, entryAssembly));
            File.WriteAllBytes(Path.Combine(directory, "plugin.json"), JsonSerializer.SerializeToUtf8Bytes(new
            {
                id, apiVersion = 2, entryAssembly, entryType = "SharedContractFixture." + type,
                dependencies = required, sharedAssemblies = new[] { leaf }
            }));
        }
    }

    private static void Expect(PluginLifecycleResult actual, PluginLifecycleResult expected)
    {
        if (actual != expected) throw new InvalidOperationException($"Expected {expected}, got {actual}.");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void DiscardCost(nuint token, byte* plugin, int pluginBytes, byte* operation, int operationBytes, ulong nanos) { }
}
