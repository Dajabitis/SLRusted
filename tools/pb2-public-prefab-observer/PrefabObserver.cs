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

public sealed class PrefabObserver : Plugin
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
    public override string Name => "PB2 declared ordinary prefab observer";
    public override string Description => "Reads only the configured Mirror spawnPrefabs list and previously reviewed ordinary prefab families.";
    public override string Author => "SLRusted";
    public override Version Version => new Version(1, 2, 0);
    public override Version RequiredApiVersion => new Version(2, 0, 0);

    public override void Enable()
    {
        if (subscribed || Environment.GetEnvironmentVariable("SLRUSTED_PB2_PREFAB_ENABLE") != "1")
            return;
        if (GameCore.Version.VersionString != GameVersion ||
            typeof(MapGeneration.RoomIdentifier).Module.ModuleVersionId.ToString("D") != GameModule ||
            typeof(Plugin).Module.ModuleVersionId.ToString("D") != ApiModule ||
            typeof(Mirror.NetworkIdentity).Module.ModuleVersionId.ToString("D") != MirrorModule ||
            typeof(GameCore.Version).Module.ModuleVersionId.ToString("D") != VersionModule)
        {
            Logger.Error("PB2 prefab capture refused: reference identity mismatch.");
            return;
        }
        string output = Environment.GetEnvironmentVariable("SLRUSTED_PB2_PREFAB_OUTPUT") ?? "";
        if (!Guid.TryParseExact(Environment.GetEnvironmentVariable("SLRUSTED_PB2_PREFAB_RUN"), "D", out run) ||
            run == Guid.Empty || !Path.IsPathRooted(output) || output.StartsWith(@"\\", StringComparison.Ordinal) ||
            output.StartsWith("//", StringComparison.Ordinal) || !Directory.Exists(output) ||
            Path.GetFullPath(output) != output)
        {
            Logger.Error("PB2 prefab capture refused: supply a new run GUID and an existing absolute local directory.");
            return;
        }
        result = Path.Combine(output, "manager-prefabs-" + run.ToString("D") + ".tsv");
        if (File.Exists(result))
        {
            Logger.Error("PB2 prefab capture refused: result already exists.");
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
            Logger.Error("PB2 prefab ready capture refused: WaitingForPlayers before MapGenerated; " + run.ToString("D"));
            return;
        }
        try
        {
            Mirror.NetworkManager manager = Mirror.NetworkManager.singleton;
            if (manager == null || manager.spawnPrefabs == null)
                throw new InvalidDataException("public_manager_or_declared_list_unavailable");
            var list = manager.spawnPrefabs;
            int total = list.Count;
            if (total > 10000) throw new InvalidDataException("declared_list_limit");
            var data = new StringBuilder();
            data.Append("pb2-manager-prefabs-v1\t").Append(GameVersion).Append("\tMapGenerated>WaitingForPlayers\t")
                .Append(run.ToString("D")).Append('\t').Append(typeof(PrefabObserver).Module.ModuleVersionId.ToString("D"))
                .Append('\t').Append(GameModule).Append('\t').Append(ApiModule).Append('\t').Append(VersionModule)
                .Append('\t').Append(MirrorModule).Append('\t').Append(Profile).Append('\n');
            data.Append("manager_list_ordinal\tstatus\tprefab_name\tasset_id_u32\tpublic_array\tfamily\tobserved_array_index\n");
            int known = 0, unclassified = 0;
            for (int ordinal=0; ordinal<total; ordinal++)
            {
                GameObject go=list[ordinal];
                string reason=null;
                if (go==null) reason="null_or_destroyed";
                else if (go==manager.playerPrefab) reason="configured_player_omitted";
                else if (go.scene.IsValid()) reason="scene_object_omitted";
                else if (go.GetComponent<ReferenceHub>() != null) reason="player_root_omitted";
                if (reason != null) { Omit(data,ordinal,reason); continue; }
                var byFamily = new List<KeyValuePair<string,Mirror.NetworkBehaviour>>();
                Classify<Interactables.Interobjects.DoorUtils.DoorVariant>(go,"door",byFamily);
                Classify<MapGeneration.Distributors.Locker>(go,"locker",byFamily);
                Classify<MapGeneration.Distributors.EmergencyGenerator>(go,"generator",byFamily);
                Classify<InventorySystem.Items.Pickups.ItemPickupBase>(go,"item_pickup",byFamily);
                Classify<AdminToys.AdminToyBase>(go,"admin_toy",byFamily);
                if (byFamily.Count==0)
                {
                    Omit(data,ordinal,"no_reviewed_ordinary_family");
                    unclassified++; continue;
                }
                Mirror.NetworkIdentity id=go.GetComponent<Mirror.NetworkIdentity>();
                if(id==null) { Omit(data,ordinal,"ordinary_root_without_identity"); continue; }
                var slots=id.NetworkBehaviours;
                string prefix=ordinal.ToString(CultureInfo.InvariantCulture)+"\tordinary\t"+Token(go.name)+"\t"
                    +id.assetId.ToString(CultureInfo.InvariantCulture)+"\t"+(slots==null?"not_initialized":"available")+"\t";
                foreach(var pair in byFamily)
                {
                    int position=-1;
                    if(slots!=null)
                        for(int i=0;i<slots.Length;i++)
                            if(System.Object.ReferenceEquals(slots[i],pair.Value))
                            {
                                if(position!=-1) throw new InvalidDataException("same_reviewed_reference_in_two_slots");
                                position=i;
                            }
                    data.Append(prefix).Append(pair.Key).Append('\t')
                        .Append(position<0?"-":position.ToString(CultureInfo.InvariantCulture)).Append('\n');
                }
                known++;
            }
            if (list.Count!=total) throw new InvalidDataException("declared_list_changed");
            data.AppendFormat(CultureInfo.InvariantCulture,"totals\t{0}\t{1}\t{2}\n",total,known,unclassified);
            string tmp=result+"."+Guid.NewGuid().ToString("N")+".partial";
            byte[] raw=new UTF8Encoding(false,true).GetBytes(data.ToString());
            using(var f=new FileStream(tmp,FileMode.CreateNew,FileAccess.Write,FileShare.None))
            { f.Write(raw,0,raw.Length); f.Flush(true); }
            File.Move(tmp,result);
            Logger.Info("PB2 public manager prefab capture complete: "+run.ToString("D"));
        }
        catch(Exception ex)
        {
            Logger.Error("PB2 public manager prefab capture failed: "+ex.GetType().Name+
                (ex is InvalidDataException?": "+ex.Message:""));
        }
    }

    private static void Omit(StringBuilder outText,int ordinal,string reason)
    {
        outText.Append(ordinal.ToString(CultureInfo.InvariantCulture)).Append('\t').Append(reason).Append("\t-\t-\t-\t-\t-\n");
    }

    private static void Classify<T>(GameObject go, string name, List<KeyValuePair<string,Mirror.NetworkBehaviour>> kinds) where T:Mirror.NetworkBehaviour
    {
        foreach(T value in go.GetComponents<T>()) kinds.Add(new KeyValuePair<string,Mirror.NetworkBehaviour>(name,value));
    }
    private static string Token(string value)
    {
        if (String.IsNullOrEmpty(value) || value.Length>1024 || value.IndexOfAny(new[]{'\0','\t','\r','\n'})>=0)
            throw new InvalidDataException("malformed_ordinary_prefab_name");
        return value;
    }
}
