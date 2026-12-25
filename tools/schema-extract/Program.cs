// Extracts the network schema of SCP: Secret Laboratory from the game's managed assemblies.
//
// Reads the DLLs with Mono.Cecil (nothing from the game is executed, except Mirror's pure
// GetStableHashCode which is used to cross-check our own hash implementation) and writes a JSON
// document that the Rust side uses for code generation and tests.
//
// Usage: schema-extract <path to SCPSL_Data/Managed> <output.json>

using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;
using Mono.Cecil;
using Mono.Cecil.Cil;

if (args.Length > 0 && args[0] == "--ordinary-empty-writers-selftest")
{
    if (args.Length != 1) { Console.Error.WriteLine("usage: --ordinary-empty-writers-selftest"); return 2; }
    try { return OrdinaryContracts.RunEmptyOrdinaryWriterSelfTest(); }
    catch (Exception e) { Console.Error.WriteLine($"ordinary empty writer selftest: {e.Message}"); return 1; }
}
if (args.Length > 0 && args[0] == "--ordinary-contracts")
{
    if (args.Length != 3) { Console.Error.WriteLine("usage: --ordinary-contracts <PB2 Managed> <fresh ordinary-contracts.json>"); return 2; }
    try { return OrdinaryContracts.Run(args[1], args[2], StableHash, IsSyncVar, ExtractWriteSteps, FieldInitializers); }
    catch (Exception e) { Console.Error.WriteLine($"ordinary contracts: {e.Message}"); return 1; }
}
if (args.Length == 4 && args[0] == "--ordinary-gameplay")
{
    try
    {
        return await ExtractOrdinaryGameplay(args[1], args[2], args[3]);
    }
    catch (Exception error)
    {
        Console.Error.WriteLine($"ordinary gameplay metadata: {error.Message}");
        return 1;
    }
}

if (args.Length != 2)
{
    Console.Error.WriteLine("usage: schema-extract <SCPSL_Data/Managed> <output.json>");
    return 2;
}

var managedDir = Path.GetFullPath(args[0]);
var outputPath = Path.GetFullPath(args[1]);

var resolver = new DefaultAssemblyResolver();
resolver.AddSearchDirectory(managedDir);
var readerParams = new ReaderParameters { AssemblyResolver = resolver };

// 15.0 moved the game code from Assembly-CSharp into Northwood.SCPSL (and
// central/versioning types into their own assemblies). Scan every layout
// that is present so one extractor serves both versions.
string[] scannedAssemblies = new string[] { "Assembly-CSharp", "Northwood.SCPSL", "Northwood.Centrals", "Northwood.Versioning", "Mirror", "Mirror.Components" }
    .Where(name => File.Exists(Path.Combine(managedDir, name + ".dll")))
    .ToArray();
var modules = scannedAssemblies
    .Select(name => ModuleDefinition.ReadModule(Path.Combine(managedDir, name + ".dll"), readerParams))
    .ToList();
var allTypes = modules.SelectMany(m => m.GetTypes().Select(t => (Module: m, Type: t))).ToList();

// Unity engine enums the toys' SyncVars and the server-specific settings reference by value
// (PrimitiveType, LightType, LightShadows, LightShape, KeyCode, TextAlignmentOptions). They live
// in the engine modules, not the scanned game assemblies, so resolve them separately; the enum
// section below appends them to the same list.
string[] unityEnumTypes =
[
    "UnityEngine.CoreModule|UnityEngine.PrimitiveType",
    "UnityEngine.CoreModule|UnityEngine.LightType",
    "UnityEngine.CoreModule|UnityEngine.LightShadows",
    "UnityEngine.CoreModule|UnityEngine.LightShape",
    "UnityEngine.CoreModule|UnityEngine.KeyCode",
    "Unity.TextMeshPro|TMPro.TextAlignmentOptions",
];
var unityEnums = new List<(ModuleDefinition Module, TypeDefinition Type)>();
foreach (var entry in unityEnumTypes)
{
    var parts = entry.Split('|');
    var module = ModuleDefinition.ReadModule(Path.Combine(managedDir, parts[0] + ".dll"), readerParams);
    var type = module.GetType(parts[1]);
    if (type == null || !type.IsEnum)
    {
        Console.Error.WriteLine($"WARNING: {parts[1]} not found in {parts[0]}");
        continue;
    }
    unityEnums.Add((module, type));
}

var schema = new Schema
{
    GameVersion = ExtractGameVersion(allTypes.Select(t => t.Type)),
    Extractor = "schema-extract 0.1",
};

// ---- Writers / readers registered by the Weaver -------------------------------------------------

// Every weaved assembly has its own GeneratedNetworkCode.
var generatedClasses = allTypes.Where(t => t.Type.FullName == "Mirror.GeneratedNetworkCode").Select(t => t.Type).ToList();
foreach (var ins in generatedClasses.SelectMany(g => g.Methods).Where(m => m.Name == "InitReadWriters").SelectMany(m => m.Body.Instructions))
{
    if (ins.OpCode != OpCodes.Stsfld || ins.Operand is not FieldReference field) continue;
    if (field.DeclaringType is not GenericInstanceType git) continue;
    var target = git.ElementType.FullName switch
    {
        "Mirror.Writer`1" => schema.Writers,
        "Mirror.Reader`1" => schema.Readers,
        _ => null,
    };
    if (target == null) continue;
    var method = FindPrevious(ins, i => i.OpCode == OpCodes.Ldftn)?.Operand as MethodReference;
    target[ClrName(git.GenericArguments[0])] = method == null ? "?" : $"{ClrName(method.DeclaringType)}::{method.Name}";
}

// Serialization steps of every Weaver-generated writer, keyed by the written type.
var generatedWriters = new Dictionary<string, List<WriteStep>>();
foreach (var m in generatedClasses.SelectMany(g => g.Methods).Where(m => m.Name.StartsWith("_Write_") && m.Parameters.Count == 2))
{
    generatedWriters[ClrName(m.Parameters[1].ParameterType)] = ExtractWriteSteps(m);
}
schema.GeneratedWriters = generatedWriters;

// ---- Network messages ---------------------------------------------------------------------------

foreach (var (module, type) in allTypes)
{
    if (!type.IsValueType || !type.Interfaces.Any(i => i.InterfaceType.FullName == "Mirror.NetworkMessage")) continue;
    var name = ClrName(type);
    schema.Messages.Add(new MessageInfo
    {
        Name = name,
        Assembly = module.Assembly.Name.Name,
        Id = (ushort)StableHash(name),
        Fields = type.Fields.Where(f => !f.IsStatic).Select(f => new FieldInfo(f.Name, ClrName(f.FieldType))).ToList(),
        Writer = schema.Writers.GetValueOrDefault(name),
        Reader = schema.Readers.GetValueOrDefault(name),
        WriteSteps = generatedWriters.GetValueOrDefault(name),
    });
}
schema.Messages.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));

var idCollisions = schema.Messages.GroupBy(m => m.Id).Where(g => g.Count() > 1).ToList();
foreach (var g in idCollisions)
    schema.Warnings.Add($"message id collision 0x{g.Key:X4}: {string.Join(", ", g.Select(m => m.Name))}");

// ---- NetworkBehaviours: SyncVars, SyncObjects, remote calls -------------------------------------

var syncVarCountCache = new Dictionary<string, int>();
foreach (var (module, type) in allTypes)
{
    if (!type.IsClass || !InheritsFrom(type, "Mirror.NetworkBehaviour")) continue;

    var info = new BehaviourInfo
    {
        Name = ClrName(type),
        Assembly = module.Assembly.Name.Name,
        Base = type.BaseType == null ? null : ClrName(type.BaseType),
        IsAbstract = type.IsAbstract,
        OverridesOnSerialize = type.Methods.Any(m => m.Name == "OnSerialize" && m.IsVirtual),
        OverridesSerializeSyncVars = type.Methods.Any(m => m.Name == "SerializeSyncVars" && m.IsVirtual),
    };

    var bitOffset = type.BaseType?.Resolve() is { } baseDef ? CountSyncVars(baseDef, syncVarCountCache) : 0;
    var initializers = FieldInitializers(type);
    foreach (var f in type.Fields.Where(IsSyncVar))
    {
        var hook = f.CustomAttributes.First(a => a.AttributeType.FullName == "Mirror.SyncVarAttribute")
            .Fields.FirstOrDefault(a => a.Name == "hook").Argument.Value as string;
        info.SyncVars.Add(new SyncVarInfo(f.Name, ClrName(f.FieldType), hook, 1UL << bitOffset++,
            initializers.GetValueOrDefault(f.Name)));
    }
    foreach (var f in type.Fields.Where(f => !f.IsStatic && InheritsFrom(f.FieldType.Resolve(), "Mirror.SyncObject")))
        info.SyncObjects.Add(new FieldInfo(f.Name, ClrName(f.FieldType)));

    var cctor = type.Methods.FirstOrDefault(m => m.IsConstructor && m.IsStatic && m.HasBody);
    if (cctor != null)
    {
        foreach (var ins in cctor.Body.Instructions)
        {
            if (ins.OpCode != OpCodes.Call || ins.Operand is not MethodReference call) continue;
            if (call.DeclaringType.FullName != "Mirror.RemoteCalls.RemoteProcedureCalls") continue;
            if (call.Name is not ("RegisterCommand" or "RegisterRpc")) continue;

            var signature = FindPrevious(ins, i => i.OpCode == OpCodes.Ldstr)?.Operand as string ?? "?";
            bool? requiresAuthority = call.Name == "RegisterCommand"
                ? ins.Previous.OpCode == OpCodes.Ldc_I4_1 ? true : ins.Previous.OpCode == OpCodes.Ldc_I4_0 ? false : null
                : null;
            var userMethod = type.Methods.FirstOrDefault(m => m.FullName == signature);
            var attr = userMethod?.CustomAttributes.FirstOrDefault(a =>
                a.AttributeType.FullName is "Mirror.CommandAttribute" or "Mirror.ClientRpcAttribute" or "Mirror.TargetRpcAttribute");
            var kind = attr?.AttributeType.Name.Replace("Attribute", "") ?? (call.Name == "RegisterCommand" ? "Command" : "Rpc?");

            info.RemoteCalls.Add(new RemoteCallInfo
            {
                Kind = kind,
                Signature = signature,
                Hash = (ushort)(StableHash(signature) & 0xFFFF),
                RequiresAuthority = requiresAuthority,
                Attributes = attr?.Fields.Concat(attr.Properties)
                    .ToDictionary(a => a.Name, a => a.Argument.Value?.ToString()),
            });
        }
    }
    schema.Behaviours.Add(info);
}
schema.Behaviours.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));

foreach (var g in schema.Behaviours.SelectMany(b => b.RemoteCalls).GroupBy(r => r.Hash).Where(g => g.Count() > 1))
    schema.Warnings.Add($"remote call hash collision 0x{g.Key:X4}: {string.Join(", ", g.Select(r => r.Signature))}");

// ---- Enums --------------------------------------------------------------------------------------

foreach (var (_, type) in allTypes.Where(t => t.Type.IsEnum && t.Module.Assembly.Name.Name != "Mirror.Components").Concat(unityEnums))
{
    var valueField = type.Fields.Single(f => f.Name == "value__");
    schema.Enums.Add(new EnumInfo
    {
        Name = ClrName(type),
        Underlying = valueField.FieldType.FullName,
        IsFlags = type.CustomAttributes.Any(a => a.AttributeType.FullName == "System.FlagsAttribute"),
        Values = type.Fields.Where(f => f.IsStatic && f.HasConstant)
            .Select(f => new EnumValue(f.Name, Convert.ToInt64(f.Constant)))
            .ToList(),
    });
}
schema.Enums.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));

// ---- Item weights: how each ItemBase subclass computes `Weight` -------------------------------

foreach (var (_, type) in allTypes)
{
    if (!type.IsClass || type.IsAbstract || !InheritsFrom(type, "InventorySystem.Items.ItemBase")) continue;
    schema.ItemWeights[ClrName(type)] = DescribeWeight(type);
    if (Implements(type, "InventorySystem.Items.IHolidayItem"))
        schema.HolidayItems[ClrName(type)] = DescribeHolidays(type);
}

// ---- Status effects: every StatusEffectBase class, with its holidays for IHolidayEffects --------

foreach (var (_, type) in allTypes)
{
    if (!type.IsClass || type.IsAbstract || !InheritsFrom(type, "CustomPlayerEffects.StatusEffectBase")) continue;
    schema.StatusEffects[ClrName(type)] = Implements(type, "CustomPlayerEffects.IHolidayEffect") ? DescribeHolidays(type) : null;
}

// ---- Static batching blockers: StaticBaker moves objects with these out of their rooms -------

foreach (var (_, type) in allTypes)
{
    if (type.IsClass && !type.IsAbstract && Implements(type, "MapGeneration.StaticHelpers.IBlockStaticBatching"))
        schema.StaticBatchingBlockers.Add(ClrName(type));
}
schema.StaticBatchingBlockers.Sort(StringComparer.Ordinal);

// ---- Hazard spawnpoints: the server config key holding each class's spawn chance ---------------

foreach (var (_, type) in allTypes)
{
    if (!type.IsClass || type.IsAbstract || !InheritsFrom(type, "MapGeneration.Distributors.HazardSpawnpointBase")) continue;
    var getter = type.Methods.FirstOrDefault(m => m.Name == "get_ServerConfigChanceName" && m.HasBody);
    var key = getter?.Body.Instructions.FirstOrDefault(i => i.OpCode == OpCodes.Ldstr)?.Operand as string;
    schema.HazardChanceKeys[ClrName(type)] = key ?? "?";
}

// ---- Central Server master key (verifies the token signing key from publickey.php) -------------

var keyCache = allTypes.FirstOrDefault(t => t.Type.FullName == "CentralServerKeyCache"
    || t.Type.FullName.EndsWith(".CentralServerKeyCache")).Type;
schema.CentralMasterKeyPem = keyCache?.Methods.Where(m => m.IsConstructor && m.IsStatic && m.HasBody)
    .SelectMany(m => m.Body.Instructions)
    .Where(i => i.OpCode == OpCodes.Ldstr)
    .Select(i => (string)i.Operand)
    .FirstOrDefault(s => s.Contains("BEGIN PUBLIC KEY"));

// ---- Cross-check our hash against Mirror's own implementation ----------------------------------

schema.HashCheck = CrossCheckHashes(
    Path.Combine(managedDir, "Mirror.dll"),
    schema.Messages.Select(m => m.Name).Concat(schema.Behaviours.SelectMany(b => b.RemoteCalls.Select(r => r.Signature))));

Directory.CreateDirectory(Path.GetDirectoryName(outputPath)!);
await using (var stream = File.Create(outputPath))
{
    await JsonSerializer.SerializeAsync(stream, schema, new JsonSerializerOptions
    {
        WriteIndented = true,
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    });
}

Console.WriteLine($"game version      {schema.GameVersion}");
Console.WriteLine($"messages          {schema.Messages.Count}");
Console.WriteLine($"behaviours        {schema.Behaviours.Count}");
Console.WriteLine($"sync vars         {schema.Behaviours.Sum(b => b.SyncVars.Count)}");
Console.WriteLine($"sync objects      {schema.Behaviours.Sum(b => b.SyncObjects.Count)}");
Console.WriteLine($"remote calls      {schema.Behaviours.Sum(b => b.RemoteCalls.Count)} " +
                  $"({string.Join(", ", schema.Behaviours.SelectMany(b => b.RemoteCalls).GroupBy(r => r.Kind).Select(g => $"{g.Key}: {g.Count()}"))})");
Console.WriteLine($"writers/readers   {schema.Writers.Count}/{schema.Readers.Count} (generated: {generatedWriters.Count})");
Console.WriteLine($"enums             {schema.Enums.Count}");
Console.WriteLine($"item weights      {schema.ItemWeights.Count} classes " +
                  $"({string.Join(", ", schema.ItemWeights.Values.GroupBy(w => w.Kind).Select(g => $"{g.Key}: {g.Count()}"))})");
Console.WriteLine($"status effects    {schema.StatusEffects.Count} ({schema.StatusEffects.Count(e => e.Value != null)} holiday)");
Console.WriteLine($"holiday items     {string.Join(", ", schema.HolidayItems.Select(h => $"{h.Key.Split('.').Last()}={h.Value.Field ?? (h.Value.Holidays == null ? "?" : string.Join("|", h.Value.Holidays))}"))}");
Console.WriteLine($"hazard chances    {string.Join(", ", schema.HazardChanceKeys.Select(h => $"{h.Key.Split('.').Last()}={h.Value}"))}");
Console.WriteLine($"central key       {(schema.CentralMasterKeyPem == null ? "NOT FOUND" : "found")}");
Console.WriteLine($"hash cross-check  {schema.HashCheck}");
foreach (var w in schema.Warnings) Console.WriteLine($"warning: {w}");
Console.WriteLine($"written to {outputPath}");
return 0;

// The bounded game-data mode is deliberately separate from the full schema producer.
static async Task<int> ExtractOrdinaryGameplay(string managedArgument, string inventoryArgument, string outputArgument)
{
    const string inventoryPin = "806784F116F23433E70E079418AC9C6216AF2B4DBF5F7B1CF153B91D052EBD2E";
    const string versionPin = "455CD12D4D53B10CF619A8EC1B5C3DE724248EBFCC2A2658CCE619CA4ADEA340";
    const string version = "15.0.0-public-beta-2-78f82a89";
    const int buildId = 27538155;

    string managed = Path.GetFullPath(managedArgument);
    string inventoryPath = Path.GetFullPath(inventoryArgument);
    string output = Path.GetFullPath(outputArgument);
    string parent = Path.GetDirectoryName(output)!;
    if (Path.GetFileName(output) != "ordinary-gameplay-metadata.json" || File.Exists(output)
        || Directory.Exists(output) || !Directory.Exists(parent))
        throw new InvalidDataException("A fresh private ordinary-gameplay-metadata.json output is required.");
    if (Path.GetDirectoryName(inventoryPath) is not { } referenceRoot
        || !string.Equals(managed, Path.Combine(referenceRoot, "SCPSL_Data", "Managed"), StringComparison.OrdinalIgnoreCase)
        || Path.GetFileName(inventoryPath) != "inventory.json")
        throw new InvalidDataException("Use the Managed directory adjacent to the trusted reference inventory.");
    if (string.Equals(parent, referenceRoot, StringComparison.OrdinalIgnoreCase)
        || parent.StartsWith(referenceRoot + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase))
        throw new InvalidDataException("Output must be outside the reference.");
    foreach (string path in new[] { managed, referenceRoot, Path.GetDirectoryName(managed)!, parent })
        if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
            throw new InvalidDataException("Linked directories are not supported.");

    static string Hash(string path)
    {
        if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
            throw new InvalidDataException("Linked inputs are not supported.");
        using var stream = File.OpenRead(path);
        return Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(stream));
    }

    string versionPath = Path.Combine(referenceRoot, "version-evidence.json");
    if (Hash(inventoryPath) != inventoryPin || Hash(versionPath) != versionPin)
        throw new InvalidDataException("Unrecognized PB2 reference inventory/version evidence.");
    using var versionEvidence = JsonDocument.Parse(File.ReadAllBytes(versionPath));
    if (versionEvidence.RootElement.GetProperty("effectiveVersion").GetString() != version
        || versionEvidence.RootElement.GetProperty("steamBuildId").GetInt32() != buildId)
        throw new InvalidDataException("Reference version mismatch.");
    using var inventory = JsonDocument.Parse(File.ReadAllBytes(inventoryPath));
    var pins = new SortedDictionary<string, string>(StringComparer.Ordinal);
    foreach (var row in inventory.RootElement.GetProperty("files").EnumerateArray())
    {
        const string prefix = "SCPSL_Data/Managed/";
        string relative = row.GetProperty("path").GetString()!;
        if (!relative.StartsWith(prefix, StringComparison.Ordinal)) continue;
        string name = relative[prefix.Length..];
        if (name != Path.GetFileName(name) || !name.EndsWith(".dll", StringComparison.Ordinal)
            || !pins.TryAdd(name, row.GetProperty("sha256").GetString()!.ToUpperInvariant()))
            throw new InvalidDataException("Invalid Managed inventory path.");
        string file = Path.Combine(managed, name);
        if (new FileInfo(file).Length != row.GetProperty("bytes").GetInt64() || Hash(file) != pins[name])
            throw new InvalidDataException("Managed input mismatch: " + name);
    }
    if (pins.Count != 175 || !Directory.EnumerateFileSystemEntries(managed)
            .Select(Path.GetFileName).ToHashSet(StringComparer.Ordinal).SetEquals(pins.Keys))
        throw new InvalidDataException("Managed inventory is incomplete or contains extra files.");

    using var resolver = new DefaultAssemblyResolver();
    foreach (string directory in resolver.GetSearchDirectories())
        resolver.RemoveSearchDirectory(directory);
    resolver.AddSearchDirectory(managed);
    var reader = new ReaderParameters { AssemblyResolver = resolver };
    using var game = ModuleDefinition.ReadModule(Path.Combine(managed, "Northwood.SCPSL.dll"), reader);
    using var versionModule = ModuleDefinition.ReadModule(Path.Combine(managed, "Northwood.Versioning.dll"), reader);
    using var unity = ModuleDefinition.ReadModule(Path.Combine(managed, "UnityEngine.CoreModule.dll"), reader);
    var modules = new[] { game, versionModule, unity };
    var unavailable = new List<string>();
    var enums = new List<EnumInfo>();
    var weights = new SortedDictionary<string, WeightInfo>(StringComparer.Ordinal);
    var holidays = new SortedDictionary<string, HolidayInfo>(StringComparer.Ordinal);
    var effects = new SortedDictionary<string, object>(StringComparer.Ordinal);

    (ModuleDefinition Module, string Name)[] enumTypes =
    [
        (game, "InventorySystem.Items.ItemType"), (game, "InventorySystem.Items.ItemCategory"),
        (game, "InventorySystem.Items.ItemFlags"), (game, "InventorySystem.Items.Usables.Scp330.CandyKindID"),
        (game, "PlayerRoles.RoleTypeId"), (game, "MapGeneration.RoomName"),
        (versionModule, "MapGeneration.Holidays.HolidayType"), (game, "MapGeneration.FacilityZone"),
        (game, "Interactables.Interobjects.ElevatorGroup"), (unity, "UnityEngine.LightType"),
        (unity, "UnityEngine.LightShadows"), (unity, "UnityEngine.PrimitiveType"),
    ];
    foreach (var (module, name) in enumTypes.OrderBy(entry => entry.Name, StringComparer.Ordinal))
    {
        var found = modules.Select(candidate => candidate.GetType(name)).Where(type => type != null).ToArray();
        if (found.Length != 1 || found[0]!.Module != module || !found[0]!.IsEnum)
        {
            unavailable.Add("enum:" + name);
            continue;
        }
        var type = found[0]!;
        enums.Add(new EnumInfo
        {
            Name = name,
            Underlying = type.Fields.Single(field => field.Name == "value__").FieldType.FullName,
            IsFlags = type.CustomAttributes.Any(a => a.AttributeType.FullName == "System.FlagsAttribute"),
            Values = type.Fields.Where(field => field.IsStatic && field.HasConstant)
                .Select(field => new EnumValue(field.Name, Convert.ToInt64(field.Constant))).ToList(),
        });
    }

    string[] itemNames =
    [
        "Armor.BodyArmor", "Coin.Coin", "Firearms.Ammo.AmmoItem", "Firearms.Firearm",
        "Firearms.ParticleDisruptor", "FlamingoTapePlayer.TapeItem", "Jailbird.JailbirdItem",
        "Keycards.ChaosKeycardItem", "Keycards.KeycardItem", "Keycards.SingleUseKeycardItem",
        "MarshmallowMan.MarshmallowItem", "MicroHID.MicroHIDItem", "Radio.RadioItem", "Scp1509.Scp1509Item",
        "ThrowableProjectiles.SnowballItem", "ThrowableProjectiles.ThrowableItem",
        "ToggleableLights.Flashlight.FlashlightItem", "ToggleableLights.Lantern.LanternItem",
        "Usables.Adrenaline", "Usables.AntiScp207", "Usables.Medkit", "Usables.Painkillers", "Usables.Scp021J",
        "Usables.Scp1344.Scp1344Item", "Usables.Scp1576.Scp1576Item", "Usables.Scp1853Item",
        "Usables.Scp207", "Usables.Scp244.Scp244Item", "Usables.Scp268", "Usables.Scp330.Scp330Bag", "Usables.Scp500",
    ];
    var holidayNames = new HashSet<string>(StringComparer.Ordinal)
    {
        "FlamingoTapePlayer.TapeItem", "MarshmallowMan.MarshmallowItem", "ThrowableProjectiles.SnowballItem",
        "ThrowableProjectiles.ThrowableItem", "Usables.Scp021J",
    };
    foreach (string itemName in itemNames)
    {
        string name = "InventorySystem.Items." + itemName;
        var type = game.GetType(name);
        if (type == null || !type.IsClass || type.IsAbstract)
        {
            unavailable.Add("item:" + name);
            continue;
        }
        var weight = DescribeWeight(type, includeCalls: false);
        if (weight.Kind == "missing") unavailable.Add("weight:" + name);
        else weights.Add(name, weight);
        if (!holidayNames.Contains(itemName)) continue;
        var rule = DescribeHolidays(type, strict: true);
        if (rule.Source == "unknown" || (rule.Source == "code" && rule.Holidays == null))
            unavailable.Add("item_holiday:" + name);
        else holidays.Add(name, rule);
    }

    // Only named, already modelled game effects. Presence is not prefab membership or ordering.
    string[] ordinaryEffects =
    [
        "Scp1853", "AmnesiaVision", "AmnesiaItems", "Asphyxiated", "Scp1344", "Scp1344Detected",
        "Bleeding", "Blurred", "Burned", "Concussed", "Corroding", "PocketCorroding", "Deafened",
        "Decontaminating", "Disabled", "Ensnared", "Exhausted", "Flashed", "Hemorrhage", "Invigorated",
        "Poisoned", "Scp207", "AntiScp207", "Invisible", "Sinkhole", "Stained", "SeveredHands",
        "RainbowTaste", "BodyshotReduction", "DamageReduction", "MovementBoost", "Vitality", "Traumatized",
        "CardiacArrest", "SoundtrackMute", "SpawnProtected", "InsufficientLighting", "Scanned",
        "Strangled", "Ghostly", "SilentWalk", "FogControl", "Slowness", "BecomingFlamingo",
        "Blindness", "SeveredEyes", "PitDeath", "Scp1576", "Fade", "Lightweight", "HeavyFooted",
        "SugarRush", "Spicy", "Prismatic", "Metal", "SugarHigh", "SugarCrave", "OrangeCandy",
        "OrangeWitness", "TraumatizedByEvil", "WhiteCandy", "SlowMetabolism", "Scp1509Resurrected",
        "NightVision", "FocusedVision", "AnomalousRegeneration", "AnomalousTarget", "MouseLock",
        "Hexed", "Grappled", "BarbedWire",
    ];
    string[] otherEffects =
    [
        "InventorySystem.Items.Usables.Scp244.Hypothermia.Hypothermia",
        "PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.Rappelling",
        "InventorySystem.Items.MarshmallowMan.MarshmallowEffect", "Scp559Effect", "Scp956Target", "Snowed",
    ];
    foreach (string name in ordinaryEffects.Select(name => "CustomPlayerEffects." + name).Concat(otherEffects))
    {
        var type = game.GetType(name);
        if (type == null || !type.IsClass || type.IsAbstract)
        {
            unavailable.Add("effect:" + name);
            effects.Add(name, new { present = false });
            continue;
        }
        HolidayInfo? rule = Implements(type, "CustomPlayerEffects.IHolidayEffect")
            ? DescribeHolidays(type, strict: true) : null;
        bool unknown = rule != null && (rule.Source == "unknown" || (rule.Source == "code" && rule.Holidays == null));
        if (unknown) unavailable.Add("effect_holiday:" + name);
        effects.Add(name, new { present = true, holiday_rule = rule, supported = !unknown });
    }

    var report = new
    {
        scope = "ordinary known gameplay metadata only",
        extractor = "schema-extract ordinary gameplay 1",
        complete_runtime = false,
        game_version = version,
        steam_build_id = buildId,
        source_inventory_sha256 = inventoryPin,
        version_evidence_sha256 = versionPin,
        metadata_modules = modules.Select(module => new { name = module.Name, sha256 = pins[module.Name] }).ToArray(),
        enums,
        item_weights = weights,
        holiday_items = holidays,
        status_effects = effects,
        explicitly_excluded = new[] { "InventorySystem.Items.DebugTools.RagdollMover (item 60)",
            "InventorySystem.Items.Test.TestItem", "CustomPlayerEffects.TemporaryBypass",
            "other classes and complete runtime schema" },
        unavailable = unavailable.Order(StringComparer.Ordinal).ToArray(),
    };
    string temporary = output + "." + Guid.NewGuid().ToString("N") + ".tmp";
    await using (var stream = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
    {
        await JsonSerializer.SerializeAsync(stream, report, new JsonSerializerOptions
        {
            WriteIndented = true,
            PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        });
    }
    File.Move(temporary, output, overwrite: false);
    Console.WriteLine($"ordinary metadata: {enums.Count} enums, {weights.Count} item rules, {holidays.Count} holiday items, {effects.Count} named effects, {unavailable.Count} unavailable");
    return unavailable.Count == 0 ? 0 : 1;
}

// Strict ordinary literal reader: reject unsupported construction rather than infer unwritten values.
static List<long>? ParseOrdinaryIntArray(Instruction end)
{
    var start = FindPrevious(end, instruction => instruction.OpCode == OpCodes.Newarr);
    if (start?.Previous is not { } size || start.Operand is not TypeReference element
        || element.FullName is not ("MapGeneration.Holidays.HolidayType" or "System.Int32")
        || !TryGetInt(size, out int length) || length < 0 || length > 1024)
        return null;
    var instructions = new List<Instruction>();
    for (var instruction = start.Next; instruction != null && instruction != end; instruction = instruction.Next)
        if (instruction.OpCode != OpCodes.Nop) instructions.Add(instruction);
    if (instructions.Count == 3 && instructions[0].OpCode == OpCodes.Dup
        && instructions[1].OpCode == OpCodes.Ldtoken && instructions[1].Operand is FieldReference blob
        && instructions[2].OpCode == OpCodes.Call && instructions[2].Operand is MethodReference method
        && method.DeclaringType.FullName == "System.Runtime.CompilerServices.RuntimeHelpers"
        && method.Name == "InitializeArray")
    {
        byte[] bytes = blob.Resolve().InitialValue;
        if (bytes.Length != length * sizeof(int)) return null;
        return Enumerable.Range(0, length).Select(index => (long)BitConverter.ToInt32(bytes, index * sizeof(int))).ToList();
    }
    if (instructions.Count != length * 4) return null;
    var values = new long[length];
    var assigned = new bool[length];
    for (int i = 0; i < instructions.Count; i += 4)
    {
        if (instructions[i].OpCode != OpCodes.Dup || !TryGetInt(instructions[i + 1], out int index)
            || index < 0 || index >= length || assigned[index] || !TryGetInt(instructions[i + 2], out int value)
            || instructions[i + 3].OpCode != OpCodes.Stelem_I4)
            return null;
        values[index] = value;
        assigned[index] = true;
    }
    return assigned.All(value => value) ? values.ToList() : null;
}

// ---- helpers ------------------------------------------------------------------------------------

// Name as reported by System.Type.FullName (nested types use '+'), which is what Mirror hashes.
static string ClrName(TypeReference t) => t.FullName.Replace('/', '+');

static int StableHash(string text)
{
    unchecked
    {
        int hash = 23;
        foreach (char c in text) hash = hash * 31 + c;
        return hash;
    }
}

// Constant field initializers (`ldarg.0; <constant>; stfld`) in the instance constructors. Fields
// whose initializer is not a plain constant are left out.
static Dictionary<string, object?> FieldInitializers(TypeDefinition type)
{
    var result = new Dictionary<string, object?>();
    foreach (var ctor in type.Methods.Where(m => m.IsConstructor && !m.IsStatic && m.HasBody))
    {
        foreach (var ins in ctor.Body.Instructions)
        {
            if (ins.OpCode != OpCodes.Stfld || ins.Operand is not FieldReference field || ins.Previous is not { } value) continue;
            if (field.DeclaringType.FullName != type.FullName || value.Previous?.OpCode != OpCodes.Ldarg_0) continue;
            var (known, constant) = value.OpCode.Code switch
            {
                Code.Ldc_I4_M1 => (true, (object?)-1),
                >= Code.Ldc_I4_0 and <= Code.Ldc_I4_8 => (true, (int)(value.OpCode.Code - Code.Ldc_I4_0)),
                Code.Ldc_I4_S => (true, (int)(sbyte)value.Operand),
                Code.Ldc_I4 => (true, (int)value.Operand),
                Code.Ldc_I8 => (true, (long)value.Operand),
                Code.Ldc_R4 => (true, (float)value.Operand),
                Code.Ldc_R8 => (true, (double)value.Operand),
                Code.Ldstr => (true, (string)value.Operand),
                Code.Ldnull => (true, null),
                _ => (false, null),
            };
            if (known) result[field.Name] = constant;
            else result.Remove(field.Name);
        }
    }
    return result;
}

static Instruction? FindPrevious(Instruction from, Func<Instruction, bool> predicate)
{
    for (var i = from.Previous; i != null; i = i.Previous)
        if (predicate(i)) return i;
    return null;
}

static bool InheritsFrom(TypeDefinition? type, string baseName)
{
    for (var t = type; t != null;)
    {
        if (t.FullName == baseName) return true;
        try { t = t.BaseType?.Resolve(); }
        catch (AssemblyResolutionException) { return false; }
    }
    return false;
}

static bool IsSyncVar(FieldDefinition f) =>
    !f.IsStatic && f.CustomAttributes.Any(a => a.AttributeType.FullName == "Mirror.SyncVarAttribute");

static int CountSyncVars(TypeDefinition type, Dictionary<string, int> cache)
{
    if (type.FullName == "Mirror.NetworkBehaviour") return 0;
    if (cache.TryGetValue(type.FullName, out var cached)) return cached;
    var inherited = type.BaseType?.Resolve() is { } b ? CountSyncVars(b, cache) : 0;
    return cache[type.FullName] = inherited + type.Fields.Count(IsSyncVar);
}

// Each call that writes to the NetworkWriter, with the field of `value` that was loaded for it.
static List<WriteStep> ExtractWriteSteps(MethodDefinition method)
{
    var steps = new List<WriteStep>();
    string? lastField = null;
    foreach (var ins in method.Body.Instructions)
    {
        if (ins.OpCode == OpCodes.Ldfld && ins.Operand is FieldReference f) lastField = f.Name;
        if (ins.OpCode != OpCodes.Call && ins.OpCode != OpCodes.Callvirt) continue;
        if (ins.Operand is not MethodReference call) continue;
        var writesToWriter = call.DeclaringType.FullName == "Mirror.NetworkWriter"
                             || call.Parameters.FirstOrDefault()?.ParameterType.FullName == "Mirror.NetworkWriter";
        if (!writesToWriter) continue;
        steps.Add(new WriteStep(lastField, $"{ClrName(call.DeclaringType)}::{call.Name}"));
        lastField = null;
    }
    return steps;
}

// `Weight` getter of an item class (searching base classes): a constant, a serialized field of
// the item, or something computed (then the methods it calls are listed).
static WeightInfo DescribeWeight(TypeDefinition type, bool includeCalls = true)
{
    for (var t = type; t != null; t = t.BaseType?.Resolve())
    {
        var getter = t.Methods.FirstOrDefault(m => m.Name == "get_Weight" && m.HasBody && !m.IsAbstract);
        if (getter == null) continue;
        var body = getter.Body.Instructions.Where(i => i.OpCode != OpCodes.Nop).ToList();
        if (body.Count == 2 && body[0].OpCode == OpCodes.Ldc_R4 && body[1].OpCode == OpCodes.Ret)
            return new WeightInfo("constant", ClrName(t), Value: (float)body[0].Operand);
        if (body.Count == 3 && body[0].OpCode == OpCodes.Ldarg_0 && body[1].OpCode == OpCodes.Ldfld && body[2].OpCode == OpCodes.Ret)
            return new WeightInfo("field", ClrName(t), Field: ((FieldReference)body[1].Operand).Name);
        if (!includeCalls) return new WeightInfo("computed", ClrName(t));
        var calls = body.Where(i => i.OpCode == OpCodes.Call || i.OpCode == OpCodes.Callvirt)
            .Select(i => $"{ClrName(((MethodReference)i.Operand).DeclaringType)}::{((MethodReference)i.Operand).Name}")
            .Distinct().ToList();
        return new WeightInfo("computed", ClrName(t), Calls: calls);
    }
    return new WeightInfo("missing", ClrName(type));
}

static bool Implements(TypeDefinition? type, string interfaceName)
{
    for (var t = type; t != null; t = t.BaseType?.Resolve())
        if (t.Interfaces.Any(i => i.InterfaceType.FullName == interfaceName)) return true;
    return false;
}

// Where an IHolidayItem gets `TargetHolidays` from: a serialized field (values live in the asset)
// or an array built in code (a getter, a constructor initializer or a static field).
static HolidayInfo DescribeHolidays(TypeDefinition type, bool strict = false)
{
    for (var t = type; t != null; t = t.BaseType?.Resolve())
    {
        var getter = t.Methods.FirstOrDefault(m => m.Name == "get_TargetHolidays" && m.HasBody);
        if (getter == null) continue;
        var body = getter.Body.Instructions.Where(i => i.OpCode != OpCodes.Nop).ToList();
        if (body.Count == 3 && body[1].OpCode == OpCodes.Ldfld && body[1].Operand is FieldReference fr)
        {
            var field = fr.Resolve();
            if (field.CustomAttributes.Any(a => a.AttributeType.FullName == "UnityEngine.SerializeField"))
                return new HolidayInfo("serialized", ClrName(t), Field: field.Name);
            var store = field.DeclaringType.Methods.Where(m => m.IsConstructor && !m.IsStatic && m.HasBody)
                .SelectMany(m => m.Body.Instructions)
                .FirstOrDefault(i => i.OpCode == OpCodes.Stfld && ((FieldReference)i.Operand).Resolve() == field);
            return new HolidayInfo("code", ClrName(t), Holidays: store == null ? null : strict ? ParseOrdinaryIntArray(store) : ParseIntArray(store));
        }
        if (body.Count == 2 && body[0].OpCode == OpCodes.Ldsfld && body[0].Operand is FieldReference sfr)
        {
            var field = sfr.Resolve();
            var store = field.DeclaringType.Methods.Where(m => m.IsConstructor && m.IsStatic && m.HasBody)
                .SelectMany(m => m.Body.Instructions)
                .FirstOrDefault(i => i.OpCode == OpCodes.Stsfld && ((FieldReference)i.Operand).Resolve() == field);
            return new HolidayInfo("code", ClrName(t), Holidays: store == null ? null : strict ? ParseOrdinaryIntArray(store) : ParseIntArray(store));
        }
        var ret = body.Last();
        return new HolidayInfo("code", ClrName(t), Holidays: strict ? ParseOrdinaryIntArray(ret) : ParseIntArray(ret));
    }
    return new HolidayInfo("unknown", ClrName(type));
}

// Values of an int-backed array literal whose construction ends right before `end`:
// `newarr` followed by either `dup; idx; value; stelem` per element or InitializeArray.
static List<long>? ParseIntArray(Instruction end)
{
    var newarr = FindPrevious(end, i => i.OpCode == OpCodes.Newarr);
    if (newarr == null || !TryGetInt(newarr.Previous, out var length)) return null;
    var values = new long[length];
    for (var i = newarr.Next; i != null && i != end; i = i.Next)
    {
        if (i.OpCode == OpCodes.Stelem_I4 && TryGetInt(i.Previous, out var value) && TryGetInt(i.Previous.Previous, out var index))
            values[index] = value;
        if (i.OpCode == OpCodes.Call && i.Operand is MethodReference m && m.Name == "InitializeArray"
            && i.Previous.OpCode == OpCodes.Ldtoken && i.Previous.Operand is FieldReference blob)
        {
            var bytes = blob.Resolve().InitialValue;
            for (int k = 0; k < length; k++) values[k] = BitConverter.ToInt32(bytes, k * 4);
        }
    }
    return values.ToList();
}

static string ExtractGameVersion(IEnumerable<TypeDefinition> types)
{
    // 15.0 moved the version type into Northwood.Versioning; accept any
    // scanned type named Version that carries Major/Minor/Revision fields.
    var version = types.FirstOrDefault(t => t.FullName == "GameCore.Version")
                ?? types.FirstOrDefault(t => t.Name == "Version"
                    && t.Fields.Any(f => f.Name == "Major")
                    && t.Fields.Any(f => f.Name == "Minor"));
    var cctor = version?.Methods.FirstOrDefault(m => m.IsConstructor && m.IsStatic);
    if (cctor == null) return "?";
    var parts = new Dictionary<string, int>();
    foreach (var ins in cctor.Body.Instructions)
    {
        if (ins.OpCode == OpCodes.Stsfld && ins.Operand is FieldReference f && f.Name is "Major" or "Minor" or "Revision"
            && ins.Previous is { } p && TryGetInt(p, out var v))
            parts[f.Name] = v;
    }
    return $"{parts.GetValueOrDefault("Major")}.{parts.GetValueOrDefault("Minor")}.{parts.GetValueOrDefault("Revision")}";
}

static bool TryGetInt(Instruction ins, out int value)
{
    value = ins.OpCode.Code switch
    {
        Code.Ldc_I4_0 => 0, Code.Ldc_I4_1 => 1, Code.Ldc_I4_2 => 2, Code.Ldc_I4_3 => 3, Code.Ldc_I4_4 => 4,
        Code.Ldc_I4_5 => 5, Code.Ldc_I4_6 => 6, Code.Ldc_I4_7 => 7, Code.Ldc_I4_8 => 8, Code.Ldc_I4_M1 => -1,
        Code.Ldc_I4_S => (sbyte)ins.Operand, Code.Ldc_I4 => (int)ins.Operand,
        _ => int.MinValue,
    };
    return value != int.MinValue;
}

static string CrossCheckHashes(string mirrorPath, IEnumerable<string> names)
{
    try
    {
        var mirror = Assembly.LoadFrom(mirrorPath);
        var method = mirror.GetType("Mirror.Extensions", throwOnError: true)!
            .GetMethod("GetStableHashCode", BindingFlags.Public | BindingFlags.Static)!;
        int checkedCount = 0, mismatches = 0;
        foreach (var name in names)
        {
            checkedCount++;
            if ((int)method.Invoke(null, [name])! != StableHash(name)) mismatches++;
        }
        return mismatches == 0 ? $"ok ({checkedCount} names hashed by Mirror.dll)" : $"FAILED: {mismatches}/{checkedCount} mismatches";
    }
    catch (Exception e)
    {
        return $"skipped: {e.GetType().Name}: {e.Message}";
    }
}

// ---- schema model -------------------------------------------------------------------------------

sealed class Schema
{
    public string GameVersion { get; set; } = "";
    public string Extractor { get; set; } = "";
    public string HashCheck { get; set; } = "";
    public List<string> Warnings { get; } = [];
    public List<MessageInfo> Messages { get; } = [];
    public List<BehaviourInfo> Behaviours { get; } = [];
    public List<EnumInfo> Enums { get; } = [];
    public SortedDictionary<string, string> Writers { get; } = new(StringComparer.Ordinal);
    public SortedDictionary<string, string> Readers { get; } = new(StringComparer.Ordinal);
    public Dictionary<string, List<WriteStep>> GeneratedWriters { get; set; } = [];
    public SortedDictionary<string, WeightInfo> ItemWeights { get; } = new(StringComparer.Ordinal);
    public SortedDictionary<string, HolidayInfo> HolidayItems { get; } = new(StringComparer.Ordinal);
    // Classes implementing IBlockStaticBatching (StaticBaker extracts their objects).
    public List<string> StaticBatchingBlockers { get; } = [];
    // StatusEffectBase classes; the value describes TargetHolidays for IHolidayEffects.
    public SortedDictionary<string, HolidayInfo?> StatusEffects { get; } = new(StringComparer.Ordinal);
    public SortedDictionary<string, string> HazardChanceKeys { get; } = new(StringComparer.Ordinal);
    public string? CentralMasterKeyPem { get; set; }
}

sealed class MessageInfo
{
    public string Name { get; set; } = "";
    public string Assembly { get; set; } = "";
    public ushort Id { get; set; }
    public List<FieldInfo> Fields { get; set; } = [];
    public string? Writer { get; set; }
    public string? Reader { get; set; }
    public List<WriteStep>? WriteSteps { get; set; }
}

sealed class BehaviourInfo
{
    public string Name { get; set; } = "";
    public string Assembly { get; set; } = "";
    public string? Base { get; set; }
    public bool IsAbstract { get; set; }
    public bool OverridesOnSerialize { get; set; }
    public bool OverridesSerializeSyncVars { get; set; }
    public List<SyncVarInfo> SyncVars { get; } = [];
    public List<FieldInfo> SyncObjects { get; } = [];
    public List<RemoteCallInfo> RemoteCalls { get; } = [];
}

sealed class RemoteCallInfo
{
    public string Kind { get; set; } = "";
    public string Signature { get; set; } = "";
    public ushort Hash { get; set; }
    public bool? RequiresAuthority { get; set; }
    public Dictionary<string, string?>? Attributes { get; set; }
}

sealed class EnumInfo
{
    public string Name { get; set; } = "";
    public string Underlying { get; set; } = "";
    public bool IsFlags { get; set; }
    public List<EnumValue> Values { get; set; } = [];
}

sealed record FieldInfo(string Name, string Type);
// Initializer: the constant the constructor assigns, if any (a null initializer is not written).
sealed record SyncVarInfo(string Name, string Type, string? Hook, ulong DirtyBit, object? Initializer = null);
sealed record WriteStep(string? Field, string Call);
sealed record EnumValue(string Name, long Value);
sealed record HolidayInfo(string Source, string DeclaredIn, string? Field = null, List<long>? Holidays = null);
sealed record WeightInfo(string Kind, string DeclaredIn, float? Value = null, string? Field = null, List<string>? Calls = null);
