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

public sealed class TargetObserver : Plugin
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
    private bool mapSeen;
    private Guid run;
    private string result = "";
    public override string Name => "PB2 eight-path world observer";
    public override string Description => "Read-only observation of eight pinned ordinary authored hierarchy paths.";
    public override string Author => "SLRusted";
    public override Version Version => new Version(1, 1, 0);
    public override Version RequiredApiVersion => new Version(2, 0, 0);

    public override void Enable()
    {
        if (subscribed || Environment.GetEnvironmentVariable("SLRUSTED_PB2_TARGET8_ENABLE") != "1")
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
        string output = Environment.GetEnvironmentVariable("SLRUSTED_PB2_TARGET8_OUTPUT") ?? "";
        if (!Guid.TryParseExact(Environment.GetEnvironmentVariable("SLRUSTED_PB2_TARGET8_RUN"), "D", out run) ||
            run == Guid.Empty || !Path.IsPathRooted(output) || output.StartsWith(@"\\", StringComparison.Ordinal) ||
            output.StartsWith("//", StringComparison.Ordinal) || !Directory.Exists(output) ||
            Path.GetFullPath(output) != output)
        {
            Logger.Error("PB2 world capture refused: supply a new run GUID and an existing absolute local directory.");
            return;
        }
        result = Path.Combine(output, "ready-target8-" + run.ToString("D") + ".tsv");
        if (File.Exists(result))
        {
            Logger.Error("PB2 world capture refused: result already exists.");
            return;
        }
        subscribed = true;
        mapSeen = false;
        ServerEvents.MapGenerated += MarkMap;
        ServerEvents.WaitingForPlayers += Capture;
    }

    public override void Disable()
    {
        if (subscribed)
        {
            ServerEvents.MapGenerated -= MarkMap;
            ServerEvents.WaitingForPlayers -= Capture;
        }
        subscribed = false;
    }

    private void MarkMap(MapGeneratedEventArgs _) { mapSeen = true; }

    private void Capture()
    {
        Disable();
        if (!mapSeen)
        {
            Logger.Error("PB2 target ready capture refused: WaitingForPlayers before MapGenerated; " + run.ToString("D"));
            return;
        }
        try
        {
            string plan = Environment.GetEnvironmentVariable("SLRUSTED_PB2_TARGET8_PLAN") ?? "";
            if (!Path.IsPathRooted(plan) || Path.GetFullPath(plan) != plan || plan.StartsWith(@"\\", StringComparison.Ordinal) ||
                plan.StartsWith("//", StringComparison.Ordinal) || new FileInfo(plan).Length != 722)
                throw new InvalidDataException("A private exact target plan is required.");
            byte[] raw = File.ReadAllBytes(plan);
            using (var digest = System.Security.Cryptography.SHA256.Create())
            {
                if (BitConverter.ToString(digest.ComputeHash(raw)).Replace("-", "").ToLowerInvariant() != PlanHash)
                    throw new InvalidDataException("Not the eight pinned paths.");
            }
            string[] targets = new UTF8Encoding(false,true).GetString(raw).TrimEnd('\n').Split('\n');
            if (targets.Length != 8) throw new InvalidDataException("Invalid target count.");
            var rows = new List<string>();
            int roomCount = Room.List.Count;
            if (roomCount == 0 || roomCount > 8192) throw new InvalidDataException("Unexpected registered room count.");
            var roots = new List<GameObject>();
            int destroyed=0, invalid=0, unloaded=0;
            foreach (Room room in Room.List)
            {
                GameObject root=room.GameObject;
                if (root == null) destroyed++;
                else if (!root.scene.IsValid()) invalid++;
                else if (!root.scene.isLoaded) unloaded++;
                else roots.Add(root);
            }
            if (roots.Count + destroyed + invalid + unloaded != roomCount)
                throw new InvalidDataException("Room registry changed during callback.");
            foreach (string line in targets)
            {
                string[] fields = line.Split('\t');
                if (fields.Length != 3) throw new InvalidDataException("Invalid target.");
                string key = fields[0], wantedRoot = fields[1], subpath = fields[2];
                int matches = 0;
                foreach (GameObject root in roots)
                {
                    if (!ExactPath.MatchesRoot(root.name, wantedRoot)) continue;
                    matches++;
                    string outcome = ExactPath.Resolve(root.transform, subpath, t => t.childCount,
                        (t, i) => t.GetChild(i), t => t.name, out Transform node);
                    string prefix = key + "\t" + Token(root.GetEntityId().ToString()) + "\t" + outcome + "\t";
                    if (outcome != "present")
                    {
                        rows.Add(prefix + MissingValues);
                        continue;
                    }
                    GameObject obj = node.gameObject;
                    // Exactly seven reviewed public component families, all on the resolved GameObject, never its subtree.
                    rows.Add(prefix + String.Format(CultureInfo.InvariantCulture, "{0}\t{1}\t{2}\t{3}\t{4}\t{5}\t{6}\t{7}\t{8}",
                        Token(obj.GetEntityId().ToString()), obj.activeInHierarchy ? "1" : "0",
                        obj.GetComponents<UnityEngine.BoxCollider>().Length,
                        obj.GetComponents<Interactables.Interobjects.DoorUtils.DoorVariant>().Length,
                        obj.GetComponents<MapGeneration.Distributors.EmergencyGenerator>().Length,
                        obj.GetComponents<Mirror.NetworkIdentity>().Length,
                        obj.GetComponents<global::BlastDoor>().Length,
                        obj.GetComponents<Interactables.Interobjects.BasicDoor>().Length,
                        obj.GetComponents<Interactables.Interobjects.PryableDoor>().Length));
                }
                if (matches == 0)
                {
                    string outcome = roots.Count == roomCount ? "no_matching_loaded_registered_room" : "no_match_in_loaded_subset";
                    rows.Add(key + "\t-\t" + outcome + "\t" + MissingValues);
                }
            }
            rows.Sort(StringComparer.Ordinal);
            var data = new StringBuilder();
            data.Append("pb2-ready-target8-v1\t").Append(GameVersion).Append("\tMapGenerated>WaitingForPlayers\t").Append(run.ToString("D"))
                .Append('\t').Append(typeof(TargetObserver).Module.ModuleVersionId.ToString("D")).Append('\t').Append(GameModule)
                .Append('\t').Append(ApiModule).Append('\t').Append(VersionModule).Append('\t').Append(MirrorModule)
                .Append('\t').Append(Profile).Append('\t').Append(PlanHash).Append('\n');
            data.Append("target_reference_key\troom_entity_id\toutcome\ttarget_entity_id\tactive_in_hierarchy\tbox_colliders\tdoor_variants\temergency_generators\tnetwork_identities\tblast_doors\tbasic_doors\tpryable_doors\n");
            foreach (string row in rows) data.Append(row).Append('\n');
            data.AppendFormat(CultureInfo.InvariantCulture,"totals\t8\t{0}\t{1}\t{2}\t{3}\t{4}\t{5}\n", roomCount, rows.Count, roots.Count, destroyed, invalid, unloaded);
            string temp = result + "." + Guid.NewGuid().ToString("N") + ".partial";
            byte[] bytes = new UTF8Encoding(false,true).GetBytes(data.ToString());
            using (var writer = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                writer.Write(bytes, 0, bytes.Length);
                writer.Flush(true);
            }
            File.Move(temp, result);
            Logger.Info("PB2 ready world targets complete: " + run.ToString("D"));
        }
        catch (Exception ex) { Logger.Error("PB2 ready world targets failed: " + ex.GetType().Name + (ex is InvalidDataException ? ": " + ex.Message : "")); }
    }

    private const string MissingValues = "-\t-\t-\t-\t-\t-\t-\t-\t-";
    private const string PlanHash = "d3bc9a0b1a0c0bbe1e60afc88d965f91f1d15b6bc0ad9dead3055a37fd957e3b";
    private static string Token(string value)
    {
        if (String.IsNullOrEmpty(value) || value.Length > 1024 || value.IndexOfAny(new[] {'\t','\r','\n','\0'}) >= 0)
            throw new InvalidDataException("Invalid Unity entity ID.");
        return value;
    }
}
