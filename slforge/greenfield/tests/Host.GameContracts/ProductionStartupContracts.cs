using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Plugin;
using Ads = SLForge.Greenfield.Wire.FirearmAdsChanged;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class ProductionStartupContracts
{
    private const nint Token = 8121;
    private const string Id = "witness.ads";
    private const string Aim = "example.aim-counter";
    private const nuint CostToken = 8123;
    private static readonly List<(nuint Token, string Plugin, string Operation, ulong Nanoseconds)> Costs = new();

    internal static void Run(string[] args)
    {
        if (args is not [_, var root, var witnessPath, var witnessHash, var aimPath, var aimHash] ||
            new[] { root, witnessPath, aimPath }.Any(path => !Path.IsPathFullyQualified(path)) ||
            Directory.Exists(root) || File.Exists(root))
            throw new ArgumentException("Expected a fresh absolute root and two pinned fixture DLL paths plus hashes.");
        Costs.Clear();
        byte[] witness = MixedPackageContracts.ReadPinned(witnessPath, witnessHash);
        byte[] aim = MixedPackageContracts.ReadPinned(aimPath, aimHash);
        var global = Scope("global");
        var port = Scope("27913");
        string flat = Path.Combine(root, "flat");
        Directory.CreateDirectory(Path.Combine(flat, "Dependencies"));
        Directory.CreateDirectory(Path.Combine(flat, "Plugins"));
        MixedPackageContracts.WriteNew(Path.Combine(flat, "Plugins", "AimCounterPlugin.dll"), aim);
        Sidecar(global.Plugins, "witness-folder", Id, [Aim]);
        Sidecar(global.Plugins, "dup-a", "witness.duplicate", []);
        Sidecar(port.Plugins, "dup-b", "witness.duplicate", []);
        string reservedName = OperatingSystem.IsWindows() ? "EMBEDDED" : "embedded";
        Sidecar(port.Plugins, reservedName, "witness.reserved", []);
        byte[] configured = JsonSerializer.SerializeToUtf8Bytes(new object[]
        {
            new { plugins=global.Plugins, dependencies=new[] {global.Dependencies}, configs=global.Configs, data=global.Data },
            new { plugins=port.Plugins, dependencies=new[] {port.Dependencies, global.Dependencies}, configs=port.Configs, data=port.Data, embeddedRoot=flat }
        });
        using var output = new StringWriter();
        using var errors = new StringWriter();
        TextWriter oldOut = Console.Out, oldError = Console.Error;
        WeakReference[] contexts;
        try
        {
            Console.SetOut(output); Console.SetError(errors);
            Need(Start(configured) == 0, "A fresh installed host did not start.");
            try
            {
                Need(Start(configured) == (int)GameOwnerStatus.AlreadyBound, "Replay acquired the existing host.");
                Need(Start([]) == (int)GameOwnerStatus.InvalidOutput, "Invalid start claimed an existing host.");
                contexts = Inspect(global.Configs, global.Data, port.Configs, port.Data);
                delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
                SLForge.Greenfield.Wire.Events table = default;
                nuint tableBytes = (nuint)sizeof(SLForge.Greenfield.Wire.Events);
                Need(get(Token, &table, tableBytes) == (int)GameOwnerStatus.BusyRetiring && table.FirearmAdsChanged == null &&
                    !ManagedEventOwner.TryEnter(Token, out _), "The host admitted an event before cost binding.");
                Need(SetCosts(Token + 1, CostToken, &ObserveCost) == (int)GameOwnerStatus.UnknownOwner &&
                    SetCosts(Token, 0, &ObserveCost) == (int)GameOwnerStatus.InvalidOutput &&
                    SetCosts(Token, CostToken, null) == (int)GameOwnerStatus.InvalidOutput &&
                    SetCosts(Token, CostToken, &ObserveCost) == 0 &&
                    SetCosts(Token, CostToken + 1, &ObserveCost) == (int)GameOwnerStatus.AlreadyBound,
                    "Invalid cost binding, replacement or cross-host acceptance.");
                Need(get(Token, &table, tableBytes) == 0 && table.FirearmAdsChanged != null,
                    "The production start did not expose its own event table.");
                Need(ManagedEventOwner.EnterPluginLifecycle(Token + 1, out _, out _) == GameOwnerStatus.UnknownOwner,
                    "Lifecycle admission accepted the wrong owner.");
                Need(ManagedEventOwner.EnterPluginLifecycle(Token, out var lifecycleOwner, out _) == GameOwnerStatus.Ok,
                    "Installed owner lifecycle admission did not identify the correct host.");
                try
                {
                    Need(lifecycleOwner!.RecaptureConfiguredPackage(Aim).DeclaredId == Aim &&
                        ManagedEventOwner.EnterPluginLifecycle(Token, out _, out _) == GameOwnerStatus.BusyRetiring,
                        "Startup did not capture the admitted origin or lifecycle admission was reentrant.");
                }
                finally { lifecycleOwner!.Exit(); }
                var row = new Ads { Connection=17, Net=22, Player=-3, Incarnation=4, Serial=3501, ItemType=25, Aimed=1 };
                Need(table.FirearmAdsChanged(Token, &row) == 0, "Aim-on failed.");
                row.Aimed=0; Need(table.FirearmAdsChanged(Token, &row) == 0, "Aim-off failed.");
                Need(Costs.Select(row => row.Plugin).SequenceEqual(new[] { Aim, Id, Aim, Id }) &&
                    Costs.All(row => row.Token == CostToken && row.Operation == "firearm_ads_changed") &&
                    Costs.Any(row => row.Nanoseconds > 0),
                    "The native sink did not observe both real subscribers for each event.");
                Need(ManagedEventOwner.TryEnter(Token, out var owner), "Original owner no longer active.");
                try { Need(Stop() == (int)GameOwnerStatus.BusyRetiring, "Stopped with a live callback lease."); }
                finally { owner!.Exit(); }
                Need(Stop() == 0, "The drained host did not stop.");
                Need(table.FirearmAdsChanged(Token, &row) == (int)NotificationStatus.HostError &&
                    get(Token, &table, (nuint)sizeof(SLForge.Greenfield.Wire.Events)) == (int)GameOwnerStatus.UnknownOwner &&
                    SetCosts(Token, CostToken, &ObserveCost) == (int)GameOwnerStatus.UnknownOwner &&
                    Stop() == (int)GameOwnerStatus.UnknownOwner && Costs.Count == 4,
                    "Retired owner still admitted a callback or remained registered.");
            }
            finally
            {
                int cleanup = Stop();
                Need(cleanup is (int)GameOwnerStatus.Ok or (int)GameOwnerStatus.UnknownOwner, "Startup cleanup remained pending.");
            }
        }
        finally
        {
            Console.SetOut(oldOut);
            Console.SetError(oldError);
            oldOut.Write(output.ToString());
            oldError.Write(errors.ToString());
        }

        var lines = output.ToString().Split(Environment.NewLine, StringSplitOptions.RemoveEmptyEntries);
        const string prefix = "SLFORGE_ADS_OWNER:";
        var records = lines.Where(line => line.StartsWith(prefix, StringComparison.Ordinal))
            .Select(line => JsonSerializer.Deserialize<JsonElement>(line[prefix.Length..])).ToArray();
        Need(records.Select(row => row.GetProperty("stage").GetString()).SequenceEqual(new[] {"ctor", "enable", "event", "event", "disable"}) &&
            records.Select(row => row.GetProperty("witness").GetString()).Distinct(StringComparer.Ordinal).Count() == 1 &&
            records.Skip(1).All(row => row.GetProperty("id").GetString() == Id) &&
            records.Select(row => row.GetProperty("count").GetInt32()).SequenceEqual(new[] {0,0,1,2,2}),
            "Unexpected constructors, enables, owners, callbacks, or disables.");
        var edges = records.Where(row => row.GetProperty("stage").GetString() == "event").ToArray();
        Need(edges[0].GetProperty("aimed").GetBoolean() && !edges[1].GetProperty("aimed").GetBoolean() &&
            edges.All(row => row.GetProperty("serial").GetInt32()==3501 && row.GetProperty("connection").GetInt32()==17 &&
                row.GetProperty("incarnation").GetUInt64()==4), "Wrong real ADS payload.");
        var refused = errors.ToString().Split(Environment.NewLine, StringSplitOptions.RemoveEmptyEntries);
        Need(refused.Length == 3 && refused.Count(line => line.Contains("(witness.duplicate): ", StringComparison.Ordinal)) == 2 &&
            refused.Any(line => line.Contains("dup-a", StringComparison.Ordinal)) && refused.Any(line => line.Contains("dup-b", StringComparison.Ordinal)) &&
            refused.Any(line => line.Contains("(witness.reserved): ", StringComparison.Ordinal) &&
                line.Contains("reserved for embedded plugin storage", StringComparison.Ordinal)), "Wrong duplicate or storage collision inventory.");
        for (int i=0; i<12 && contexts.Any(reference => reference.IsAlive); i++)
        { GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect(); }
        Need(contexts.All(reference => !reference.IsAlive), "The configuration still roots a stopped plugin context.");
        var off = Scope("off");
        string offPackage = Directory.CreateDirectory(Path.Combine(off.Plugins, reservedName)).FullName;
        MixedPackageContracts.WriteNew(Path.Combine(offPackage, "AimCounterPlugin.dll"), aim);
        MixedPackageContracts.WriteNew(Path.Combine(offPackage, "plugin.json"), JsonSerializer.SerializeToUtf8Bytes(
            new { id = "off.reserved", apiVersion = 2, entryAssembly = "AimCounterPlugin.dll", entryType = "Example.AimCounterPlugin" }));
        byte[] offConfig = JsonSerializer.SerializeToUtf8Bytes(new object[]
        {
            new { plugins = off.Plugins, dependencies = new[] { off.Dependencies }, configs = off.Configs, data = off.Data }
        });
        var offHost = new GameHost(ManagedNotificationSession.Bind, static (_,_,_) => { }, static (_,_,_) => { });
        try
        {
            var rejected = SLForge.Host.Packages.ManagedPackageBatch.CaptureConfigured(offConfig, typeof(Plugin)).LoadAvailable(offHost.Plugins);
            using var active = offHost.Plugins.EnterCallbacks();
            Need(rejected.Count == 0 && active.Count == 1 && active[0].Owner.Id == "off.reserved" &&
                active[0].Instance.ConfigurationDirectory == Path.Combine(off.Configs, reservedName),
                "A scope with Embedded OFF incorrectly reserved the external package's normal data.");
        }
        finally { offHost.Plugins.StopAll(); }
        foreach (var row in Costs)
            Console.WriteLine($"SLFORGE_ADS_COST:{row.Token}:{row.Plugin}:{row.Operation}:{row.Nanoseconds}");
        Console.WriteLine($"PASS: production component, {Id}; 1 ctor, 1 enable, 2 ordered ADS, 1 disable; one generation, 2 duplicate origins, 2 collectible contexts, 4 attributed plugin calls, no post-stop delivery");

        (string Plugins,string Dependencies,string Configs,string Data) Scope(string name) =>
            (Make("plugins",name),Make("dependencies",name),Make("configs",name),Make("data",name));
        string Make(string kind,string name) => Directory.CreateDirectory(Path.Combine(root,"SLForge",kind,name)).FullName;
        void Sidecar(string plugins,string folder,string id,string[] dependencies)
        {
            string target=Directory.CreateDirectory(Path.Combine(plugins,folder)).FullName;
            MixedPackageContracts.WriteNew(Path.Combine(target,"FixturePlugin.dll"),witness);
            MixedPackageContracts.WriteNew(Path.Combine(target,"plugin.json"),JsonSerializer.SerializeToUtf8Bytes(
                new {id,apiVersion=2,entryAssembly="FixturePlugin.dll",entryType="AdsOwnerWitness",dependencies}));
        }
    }

    internal static void RunSidecarAdmission(string[] args)
    {
        if (args is not [_, var root, var witnessPath, var witnessHash, var legacyPath, var legacyHash] ||
            new[] { root, witnessPath, legacyPath }.Any(path => !Path.IsPathFullyQualified(path)) ||
            Directory.Exists(root) || File.Exists(root))
            throw new ArgumentException("Expected a fresh absolute root and pinned current and old-contract fixture DLLs.");

        byte[] witness = MixedPackageContracts.ReadPinned(witnessPath, witnessHash);
        byte[] legacy = MixedPackageContracts.ReadPinned(legacyPath, legacyHash);
        string plugins = Directory.CreateDirectory(Path.Combine(root, "plugins")).FullName;
        string configs = Directory.CreateDirectory(Path.Combine(root, "configs")).FullName;
        string data = Directory.CreateDirectory(Path.Combine(root, "data")).FullName;
        string duplicate = Stage("duplicate-field",
            """{"id":"duplicate-field","apiVersion":2,"entryAssembly":"Missing.dll","entryType":"Ordinary","ENTRYTYPE":"Ordinary"}""");
        string incompatible = Stage("old-sdk",
            """{"id":"old-sdk","apiVersion":2,"entryAssembly":"LegacyAdmissionProbe.dll","entryType":"SLForge.NamedAdmission.Tests.AdmissionProbe"}""");
        MixedPackageContracts.WriteNew(Path.Combine(incompatible, "LegacyAdmissionProbe.dll"), legacy);
        string current = Stage("current-sdk",
            """{"ID":"current-sdk","ApiVERSION":2,"EntryAssembly":"RoundPostWitness.dll","EntryType":"RoundPostWitness"}""");
        MixedPackageContracts.WriteNew(Path.Combine(current, "RoundPostWitness.dll"), witness);

        byte[] scopes = JsonSerializer.SerializeToUtf8Bytes(
            new[] { new { plugins, configs, data, dependencies = Array.Empty<string>() } });
        const string witnessVariable = "SLFORGE_ROUND_POST_LOG";
        const string legacyVariable = "SLFORGE_NAMED_ADMISSION_MARKER";
        string witnessLog = Path.Combine(root, "current-lifecycle.txt");
        string legacyLog = Path.Combine(root, "old-lifecycle.txt");
        string? previousWitness = Environment.GetEnvironmentVariable(witnessVariable);
        string? previousLegacy = Environment.GetEnvironmentVariable(legacyVariable);
        using var output = new StringWriter();
        using var errors = new StringWriter();
        TextWriter previousOut = Console.Out;
        TextWriter previousError = Console.Error;
        int stopStatus;
        try
        {
            Environment.SetEnvironmentVariable(witnessVariable, witnessLog);
            Environment.SetEnvironmentVariable(legacyVariable, legacyLog);
            Console.SetOut(output);
            Console.SetError(errors);
            Need(Start(scopes) == 0, "Greenfield production startup refused the ordinary scope.");
            Need(File.ReadAllLines(witnessLog).SequenceEqual(["enable"]) && !File.Exists(legacyLog),
                "Only the current SDK witness should activate.");
        }
        finally
        {
            stopStatus = Stop();
            Console.SetOut(previousOut);
            Console.SetError(previousError);
            Environment.SetEnvironmentVariable(witnessVariable, previousWitness);
            Environment.SetEnvironmentVariable(legacyVariable, previousLegacy);
            previousOut.Write(output.ToString());
            previousError.Write(errors.ToString());
        }

        string[] refusals = errors.ToString().Split(Environment.NewLine, StringSplitOptions.RemoveEmptyEntries);
        const string expectedContractMismatch =
            "Demanded: SLFORGE.SDK, Version=1.0.0.0, Culture=neutral, PublicKeyToken=null. " +
            "Found: SLFORGE.SDK, Version=2.0.0.0, Culture=neutral, PublicKeyToken=null.";
        Need(stopStatus == 0 && File.ReadAllLines(witnessLog).SequenceEqual(["enable", "disable"]) &&
            !File.Exists(legacyLog) && output.ToString().Contains("started: 1 active, 2 refused.", StringComparison.Ordinal),
            "Wrong Greenfield active roster or SDK2 lifecycle.");
        Need(refusals.Length == 2 && refusals.Any(line => line.Contains(
                $"refused {Path.GetFileName(Path.GetDirectoryName(duplicate))}/{Path.GetFileName(duplicate)}: Duplicate sidecar manifest field.", StringComparison.Ordinal)) &&
            refusals.Any(line => line.Contains($"refused {Path.GetFileName(Path.GetDirectoryName(incompatible))}/{Path.GetFileName(incompatible)} (old-sdk): Trusted contract mismatch.", StringComparison.Ordinal) &&
                line.EndsWith(expectedContractMismatch, StringComparison.Ordinal)),
            "Sidecar ambiguity or the SDK assembly contract was not refused at the expected boundary.");
        Console.WriteLine("PASS: Greenfield refused duplicate sidecar fields and the old SDK reference; mixed-case SDK2 witness activated and stopped.");

        string Stage(string folder, string manifest)
        {
            string package = Directory.CreateDirectory(Path.Combine(plugins, folder)).FullName;
            MixedPackageContracts.WriteNew(Path.Combine(package, "plugin.json"), Encoding.UTF8.GetBytes(manifest));
            return package;
        }
    }

    private static int Start(byte[] scopes)
    {
        Services services = new() {Bytes=(uint)sizeof(Services), Major=Services.ContractMajor};
        delegate* unmanaged[Cdecl]<nint,nint,void*,nuint,void*,nuint,int> start=&GameIngress.StartGameHostV2;
        fixed (byte* bytes=scopes)
        {
            GameIngress.StartupInputs inputs = new() { Scopes = bytes, ScopeBytes = (nuint)scopes.Length };
            return start(Token, 8122, &services, services.Bytes, &inputs, (nuint)sizeof(GameIngress.StartupInputs));
        }
    }

    private static int SetCosts(nint ownerToken, nuint costToken,
        delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void> sink)
    {
        delegate* unmanaged[Cdecl]<nint, nuint, delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void>, int> bind =
            &GameIngress.SetGameCostSink;
        return bind(ownerToken, costToken, sink);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void ObserveCost(nuint token, byte* id, int idLength, byte* op, int opLength, ulong nanos)
    {
        try
        {
            if (id == null || op == null || idLength is < 1 or > 128 || opLength is < 1 or > 128) return;
            Costs.Add((token, Encoding.UTF8.GetString(id, idLength), Encoding.UTF8.GetString(op, opLength), nanos));
        }
        catch (Exception) { /* A missing record fails the caller's exact inventory; do not throw across the ABI. */ }
    }

    private static int Stop()
    {
        delegate* unmanaged[Cdecl]<nint,int> stop=&GameIngress.StopGameHost;
        return stop(Token);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference[] Inspect(string globalConfigs,string globalData,string portConfigs,string portData)
    {
        Need(ManagedEventOwner.Lookup(Token,out var owner)==GameOwnerStatus.Ok,"Host owner lookup failed.");
        var host=(GameHost?)typeof(ManagedEventOwner).GetField("installedHost",BindingFlags.Instance|BindingFlags.NonPublic)!.GetValue(owner);
        if (host is null) throw new InvalidDataException("This is not a production host.");
        using var active=host.Plugins.EnterCallbacks();
        Need(active.Count==2,"A duplicate loaded, or an external/embedded dependency failed.");
        string hashed=Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(Aim)));
        string[] ids=[Aim,Id];
        string[] configs=[Path.Combine(portConfigs,"embedded",hashed),Path.Combine(globalConfigs,"witness-folder")];
        string[] data=[Path.Combine(portData,"embedded",hashed),Path.Combine(globalData,"witness-folder")];
        var weak=new WeakReference[2];
        for (int i=0;i<2;i++)
        {
            var row=active[i];
            var context=AssemblyLoadContext.GetLoadContext(row.Instance.GetType().Assembly);
            Need(row.Owner.Id==ids[i] && row.Instance.Id==ids[i] && row.Instance.ConfigurationDirectory==configs[i] &&
                row.Instance.DataDirectory==data[i] && context is {IsCollectible:true}, "Scope, generation or storage mismatch.");
            weak[i]=new WeakReference(context);
        }
        return weak;
    }

    private static void Need(bool condition,string message)
    {
        if (!condition) throw new InvalidDataException(message);
    }
}
