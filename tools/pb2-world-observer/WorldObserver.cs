using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Wrappers;
using LabApi.Loader.Features.Plugins;
using UnityEngine;
using Logger = LabApi.Features.Console.Logger;

namespace SLRusted.Pb2Observations;

public sealed class WorldObserver : Plugin
{
    private const string GameVersion = "15.0.0-public-beta-2-78f82a89";
#if PB2_LINUX
    private const string Profile = "linux";
    private const string MirrorModule = "ecd95327-1a6d-4731-b171-c569015c6318";
    private const string GameModule = "220bfbd5-0aa5-4073-a9d1-93711487ac78";
    private const string VersionModule = "f0e0f183-baa8-480c-a9a8-beef054553d5";
#else
    private const string Profile = "windows";
    private const string MirrorModule = "71b5209e-d55b-4da0-b6ef-fab89fbdf824";
    private const string GameModule = "089a01e2-f047-4e00-bc30-fadd70a8a3f2";
    private const string VersionModule = "92f0a68b-79b9-47b6-abec-f48465ad9158";
#endif
    private const string ApiModule = "6581733d-ea82-4e93-a4d3-9b7e9255341c";
    private bool subscribed;
    private Guid run;
    private string result = "";
    public override string Name => "PB2 generated world observer";
    public override string Description => "One passive sample of public LabAPI world registries at MapGenerated.";
    public override string Author => "SLRusted";
    public override Version Version => new Version(1, 1, 0);
    public override Version RequiredApiVersion => new Version(2, 0, 0);

    public override void Enable()
    {
        if (subscribed || Environment.GetEnvironmentVariable("SLRUSTED_PB2_WORLD_ENABLE") != "1")
            return;
        if (GameCore.Version.VersionString != GameVersion ||
            typeof(MapGeneration.RoomIdentifier).Module.ModuleVersionId.ToString("D") != GameModule ||
            typeof(Plugin).Module.ModuleVersionId.ToString("D") != ApiModule ||
            typeof(Mirror.NetworkIdentity).Module.ModuleVersionId.ToString("D") != MirrorModule ||
            typeof(GameCore.Version).Module.ModuleVersionId.ToString("D") != VersionModule)
        {
            Logger.Error("PB2 world capture refused: reference identity mismatch.");
            return;
        }
        string output = Environment.GetEnvironmentVariable("SLRUSTED_PB2_WORLD_OUTPUT") ?? "";
        if (!Guid.TryParseExact(Environment.GetEnvironmentVariable("SLRUSTED_PB2_WORLD_RUN"), "D", out run) ||
            run == Guid.Empty || !Path.IsPathRooted(output) || output.StartsWith(@"\\", StringComparison.Ordinal) ||
            output.StartsWith("//", StringComparison.Ordinal) || !Directory.Exists(output) ||
            Path.GetFullPath(output) != output)
        {
            Logger.Error("PB2 world capture refused: supply a new run GUID and an existing absolute local directory.");
            return;
        }
        result = Path.Combine(output, "observed-world-" + run.ToString("D") + ".tsv");
        if (File.Exists(result) || File.Exists(result + ".rejected"))
        {
            Logger.Error("PB2 world capture refused: result already exists.");
            return;
        }
        subscribed = true;
        ServerEvents.MapGenerated += Capture;
    }

    public override void Disable()
    {
        if (subscribed)
            ServerEvents.MapGenerated -= Capture;
        subscribed = false;
    }

    private void Capture(MapGeneratedEventArgs _)
    {
        Disable();
        try
        {
            var rows = new List<string>();
            var seen = new Dictionary<string, bool>(StringComparer.Ordinal);
            var rejected = new List<string>();
            int rooms = 0, doors = 0, lockers = 0, generators = 0, doorOrdinal = 0;
            foreach (Room item in Room.List)
            {
                Observe(rejected, "room", rooms, () => Add(rows, seen, "room", item.Name.ToString(), item.GameObject, null));
                rooms++;
            }
            if (rooms == 0) rejected.Add("room\t-\tempty_registry");
            foreach (Door item in Door.List)
            {
                if (!item.IsPrefab)
                {
                    Observe(rejected, "door", doorOrdinal, () => Add(rows, seen, "door", item.DoorName.ToString(), item.GameObject, item.Base.netIdentity));
                    doors++;
                }
                doorOrdinal++;
            }
            foreach (Locker item in Locker.List)
            {
                Observe(rejected, "locker", lockers, () => Add(rows, seen, "locker", item.SpawnableType.ToString(), item.Base.gameObject, item.Base.netIdentity));
                lockers++;
            }
            foreach (Generator item in Generator.List)
            {
                Observe(rejected, "generator", generators, () => Add(rows, seen, "generator", "EmergencyGenerator", item.Base.gameObject, item.Base.netIdentity));
                generators++;
            }
            if (rejected.Count != 0)
            {
                string detail = String.Format(CultureInfo.InvariantCulture,
                    "pb2-world-rejected-v1\t{0}\t{1}\t{2}\t{3}\nregistry\tordinal\treason\n", run.ToString("D"),
                    typeof(WorldObserver).Module.ModuleVersionId.ToString("D"), Profile, rejected.Count);
                WriteNew(result + ".rejected", detail + String.Join("\n", rejected) + "\n");
                Logger.Error("PB2 public world capture rejected: " + run.ToString("D") + "; first=" + rejected[0].Replace('\t', ':') +
                    "; count=" + rejected.Count.ToString(CultureInfo.InvariantCulture));
                return;
            }
            rows.Sort(StringComparer.Ordinal);
            var data = new StringBuilder();
            data.Append("pb2-public-world-v2\t").Append(GameVersion).Append("\tMapGenerated\t").Append(run.ToString("D"))
                .Append('\t').Append(typeof(WorldObserver).Module.ModuleVersionId.ToString("D")).Append('\t')
                .Append(GameModule).Append('\t').Append(ApiModule).Append('\t').Append(VersionModule).Append('\t').Append(MirrorModule).Append('\t').Append(Profile).Append('\n');
            data.Append("kind\tunity_entity_id\ttype\tobject_name\tworld_x_f32\tworld_y_f32\tworld_z_f32\tmirror_identity\tasset_id_u32\tscene_id_u64\tnet_id_u32\n");
            foreach (string row in rows) data.Append(row).Append('\n');
            data.AppendFormat(CultureInfo.InvariantCulture, "totals\t{0}\t{1}\t{2}\t{3}\n", rooms, doors, lockers, generators);
            WriteNew(result, data.ToString());
            Logger.Info("PB2 public world capture complete: " + run.ToString("D"));
        }
        catch (Exception ex)
        {
            Logger.Error("PB2 public world capture failed: " + ex.GetType().Name);
        }
    }

    private static void WriteNew(string path, string data)
    {
        string temp = path + "." + Guid.NewGuid().ToString("N") + ".partial";
        byte[] bytes = new UTF8Encoding(false, true).GetBytes(data);
        using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
        {
            stream.Write(bytes, 0, bytes.Length);
            stream.Flush(true);
        }
        File.Move(temp, path);
    }

    private sealed class RejectedRow : Exception
    {
        public RejectedRow(string code) : base(code) { }
    }

    private static void Observe(List<string> rejected, string kind, int ordinal, Action read)
    {
        try { read(); }
        catch (RejectedRow error)
        {
            if (rejected.Count >= 100000) throw new InvalidDataException("Too many rejected rows.");
            rejected.Add(kind + "\t" + ordinal.ToString(CultureInfo.InvariantCulture) + "\t" + error.Message);
        }
    }

    private static void Add(List<string> rows, Dictionary<string, bool> seen, string kind, string type, GameObject go, Mirror.NetworkIdentity identity)
    {
        if (go == null) throw new RejectedRow("null_or_destroyed_game_object");
        if (!go.scene.IsValid()) throw new RejectedRow("invalid_scene");
        if (!go.scene.isLoaded) throw new RejectedRow("scene_not_loaded");
        if (rows.Count >= 100000) throw new RejectedRow("row_limit");
        string id = Token(go.GetEntityId().ToString(), "entity_id");
        string key = kind + "\t" + id;
        if (seen.ContainsKey(key))
            throw new RejectedRow("duplicate_registry_game_object");
        Vector3 p = go.transform.position;
        string mirror = kind == "room" ? "no_public_identity\t-\t-\t-" : "none_at_callback\t-\t-\t-";
        if (identity != null)
            mirror = String.Format(CultureInfo.InvariantCulture, "present\t{0}\t{1}\t{2}", identity.assetId, identity.sceneId, identity.netId);
        rows.Add(key + "\t" + Token(type, "type") + "\t" + Token(go.name, "name") + "\t" + Bits(p.x, "x") + "\t" + Bits(p.y, "y") + "\t" + Bits(p.z, "z") + "\t" + mirror);
        seen.Add(key, true);
    }

    private static string Token(string value, string field)
    {
        if (value == null) throw new RejectedRow(field + "_null");
        if (value.Length == 0) throw new RejectedRow(field + "_empty");
        if (value.Length > 1024) throw new RejectedRow(field + "_too_long");
        if (value.IndexOfAny(new[] {'\t','\r','\n','\0'}) >= 0)
            throw new RejectedRow(field + "_invalid_delimiter");
        return value;
    }

    private static string Bits(float value, string axis)
    {
        if (float.IsNaN(value) || float.IsInfinity(value)) throw new RejectedRow("position_" + axis + "_nonfinite");
        return BitConverter.ToUInt32(BitConverter.GetBytes(value), 0).ToString("x8", CultureInfo.InvariantCulture);
    }
}