using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Wrappers;
using LabApi.Loader.Features.Plugins;
using UnityEngine;
using Logger=LabApi.Features.Console.Logger;

namespace SLRusted.Pb2Observations;

internal sealed class AuthorityReadyContext
{
    internal readonly IReadOnlyList<GameObject> Roots;
    internal readonly int RoomCount,Excluded;
    internal readonly Guid Run;
    private readonly Dictionary<Mirror.NetworkBehaviour,bool> knownComponents=new Dictionary<Mirror.NetworkBehaviour,bool>(ComponentReferenceComparer.Instance);
    internal AuthorityReadyContext(List<GameObject> roots,int roomCount,int excluded,Guid run)
    {Roots=roots.AsReadOnly();RoomCount=roomCount;Excluded=excluded;Run=run;}
    // One claim per resolved exact known reference across every fixed reviewed Ready module.
    // Never use Unity overloaded equality, instance IDs, or guessed aliases for deduplication.
    internal void ClaimKnownComponent(Mirror.NetworkBehaviour component)
    {
        if(component==null||knownComponents.ContainsKey(component))throw new InvalidDataException("Duplicate or absent live target reference across exact planned keys/modules.");
        knownComponents.Add(component,true);
    }
    private sealed class ComponentReferenceComparer:IEqualityComparer<Mirror.NetworkBehaviour>
    {
        internal static readonly ComponentReferenceComparer Instance=new ComponentReferenceComparer();
        public bool Equals(Mirror.NetworkBehaviour a,Mirror.NetworkBehaviour b)=>System.Object.ReferenceEquals(a,b);
        public int GetHashCode(Mirror.NetworkBehaviour x)=>System.Runtime.CompilerServices.RuntimeHelpers.GetHashCode(x);
    }
}

/// <summary>Fixed, bounded module observation; strings retain UNKNOWN/NOT_APPLICABLE instead of fabricating data.</summary>
internal sealed class AuthorityModuleResult
{
    internal readonly string Name,Schema,PlanSha;
    internal readonly string[] Columns;
    internal readonly List<string[]> Rows;
    internal AuthorityModuleResult(string name,string schema,string planSha,string[] columns,List<string[]> rows)
    {
        if(name.Length==0 || schema.Length==0 || planSha.Length!=64 || !Hex(planSha) ||
            columns.Length==0 || columns.Length>64 || rows.Count==0 || rows.Count>108*8192)
            throw new InvalidDataException("Invalid bounded authority module shape.");
        var uniqueColumns=new Dictionary<string,bool>(StringComparer.Ordinal);
        foreach(string col in columns){if(!Safe(col)||uniqueColumns.ContainsKey(col))throw new InvalidDataException("Invalid authority module columns.");uniqueColumns.Add(col,true);}
        foreach(string[] row in rows)
        {if(row.Length!=columns.Length)throw new InvalidDataException("Invalid authority module row.");foreach(string field in row)if(!Safe(field))throw new InvalidDataException("Invalid authority module field.");}
        Name=name;Schema=schema;PlanSha=planSha;Columns=columns;Rows=rows;
    }
    private static bool Safe(string value)=>!String.IsNullOrEmpty(value)&&value.Length<=1024&&value.IndexOfAny(new[]{'\r','\n','\t'})<0;
    private static bool Hex(string value)
    {foreach(char c in value)if(!((c>='0'&&c<='9')||(c>='a'&&c<='f')))return false;return true;}
    internal string Digest()
    {
        // Canonical exact column roster plus each row: no JSON escaping or locale dependency.
        var canonical=new StringBuilder();canonical.Append(String.Join("\t",Columns)).Append('\n');
        foreach(string[] row in Rows)canonical.Append(String.Join("\t",row)).Append('\n');
        using(var sha=SHA256.Create())return BitConverter.ToString(sha.ComputeHash(new UTF8Encoding(false,true).GetBytes(canonical.ToString()))).Replace("-","").ToLowerInvariant();
    }
}

public sealed class PB2AuthorityObserver : Plugin
{
    private const string GameVersion="15.0.0-public-beta-2-78f82a89";
#if PB2_LINUX
    private const string Profile="linux",MirrorModule="ecd95327-1a6d-4731-b171-c569015c6318",GameModule="220bfbd5-0aa5-4073-a9d1-93711487ac78",VersionModule="f0e0f183-baa8-480c-a9a8-beef054553d5";
#else
    private const string Profile="windows",MirrorModule="71b5209e-d55b-4da0-b6ef-fab89fbdf824",GameModule="089a01e2-f047-4e00-bc30-fadd70a8a3f2",VersionModule="92f0a68b-79b9-47b6-abec-f48465ad9158";
#endif
    private const string ApiModule="6581733d-ea82-4e93-a4d3-9b7e9255341c";
    private bool subscribed;
    private int observedMapCallbacks;
    private Guid run;
    private string result="";
    public override string Name=>"PB2AuthorityObserver";
    public override string Description=>"Bounded passive ordinary PB2 public authority evidence; not full runtime admission.";
    public override string Author=>"SLRusted";
    public override Version Version=>new Version(1,0,0);
    public override Version RequiredApiVersion=>new Version(2,0,0);
    public override void Enable()
    {
        if(subscribed||Environment.GetEnvironmentVariable("SLRUSTED_PB2_AUTHORITY_ENABLE")!="1")return;
        if(GameCore.Version.VersionString!=GameVersion||typeof(MapGeneration.RoomIdentifier).Module.ModuleVersionId.ToString("D")!=GameModule||
            typeof(Plugin).Module.ModuleVersionId.ToString("D")!=ApiModule||typeof(Mirror.NetworkIdentity).Module.ModuleVersionId.ToString("D")!=MirrorModule||
            typeof(GameCore.Version).Module.ModuleVersionId.ToString("D")!=VersionModule)
        {Logger.Error("PB2 authority capture refused: reference identity mismatch.");return;}
        string output=Environment.GetEnvironmentVariable("SLRUSTED_PB2_AUTHORITY_OUTPUT")??"";
        if(!Guid.TryParseExact(Environment.GetEnvironmentVariable("SLRUSTED_PB2_AUTHORITY_RUN"),"D",out run)||run==Guid.Empty||
            !Path.IsPathRooted(output)||output.StartsWith(@"\\",StringComparison.Ordinal)||output.StartsWith("//",StringComparison.Ordinal)||!Directory.Exists(output)||
            Path.GetFullPath(output)!=output||(File.GetAttributes(output)&FileAttributes.ReparsePoint)!=0)
        {Logger.Error("PB2 authority capture refused: exact private local directory/run required.");return;}
        result=Path.Combine(output,"pb2-authority-ready-"+run.ToString("D")+".json");
        if(File.Exists(result)){Logger.Error("PB2 authority capture refused: result already exists.");return;}
        subscribed=true;observedMapCallbacks=0;ServerEvents.MapGenerated+=MarkMap;ServerEvents.WaitingForPlayers+=CaptureReady;
    }
    public override void Disable()
    {
        if(subscribed){ServerEvents.MapGenerated-=MarkMap;ServerEvents.WaitingForPlayers-=CaptureReady;}
        subscribed=false;
    }
    private void MarkMap(MapGeneratedEventArgs _){if(observedMapCallbacks<2)observedMapCallbacks++;}
    private void CaptureReady()
    {
        // Exactly the first observed local MapGenerated callback followed by the first Ready.
        // Sequence numbers are observer callback order, not a game generation ID/time.
        string capturedUtc=DateTime.UtcNow.ToString("O",CultureInfo.InvariantCulture);
        Disable();
        if(observedMapCallbacks!=1){Logger.Error("PB2 authority capture refused: first Ready requires exactly one preceding MapGenerated; "+run.ToString("D"));return;}
        try
        {
            int roomCount=Room.List.Count;if(roomCount==0||roomCount>8192)throw new InvalidDataException("Unexpected registered room count.");
            var roots=new List<GameObject>();int excluded=0;
            foreach(Room room in Room.List)
            {
                GameObject root=room.GameObject;
                if(root==null||!root.scene.IsValid()||!root.scene.isLoaded||!root.activeInHierarchy)excluded++;
                else
                {foreach(GameObject existing in roots)if(System.Object.ReferenceEquals(existing,root))throw new InvalidDataException("Duplicate live room reference.");roots.Add(root);}
            }
            if(roots.Count+excluded!=roomCount||Room.List.Count!=roomCount)throw new InvalidDataException("Room registry changed during callback.");
            var ctx=new AuthorityReadyContext(roots,roomCount,excluded,run);
            // Fixed independently reviewed module composition. Optional modules are not probed,
            // dynamically loaded, or silently reported as observed. One callback, one artifact.
            var modules=new List<AuthorityModuleResult>{ReadyStateModule.Capture(ctx),GlassReadyModule.Capture(ctx)};
            if(Room.List.Count!=roomCount)throw new InvalidDataException("Room registry changed during callback.");
            var moduleNames=new Dictionary<string,bool>(StringComparer.Ordinal);foreach(AuthorityModuleResult m in modules){if(moduleNames.ContainsKey(m.Name))throw new InvalidDataException("Duplicate module name.");moduleNames.Add(m.Name,true);}
            string json=Envelope(ctx,modules,capturedUtc);byte[] bytes=new UTF8Encoding(false,true).GetBytes(json);
            if(bytes.Length>=8*1024*1024)throw new InvalidDataException("Observation exceeds private receipt limit.");
            string temp=result+"."+Guid.NewGuid().ToString("N")+".partial";
            using(var f=new FileStream(temp,FileMode.CreateNew,FileAccess.Write,FileShare.None)){f.Write(bytes,0,bytes.Length);f.Flush(true);}
            File.Move(temp,result);
            Logger.Info("PB2 authority Ready capture complete: "+run.ToString("D"));
        }
        catch(Exception ex){Logger.Error("PB2 authority Ready capture failed: "+ex.GetType().Name+(ex is InvalidDataException ? ": "+ex.Message : ""));}
    }
    private static string Envelope(AuthorityReadyContext ctx,List<AuthorityModuleResult> modules,string capturedUtc)
    {
        var b=new StringBuilder();b.Append("{\"format\":\"pb2-authority-observer-v1\",\"build_id\":27538155,\"game_version\":");Q(b,GameVersion);
        b.Append(",\"phase\":\"MapGenerated>WaitingForPlayers\",\"run_guid\":");Q(b,ctx.Run.ToString("D"));
        b.Append(",\"captured_utc_iso\":");Q(b,capturedUtc);b.Append(",\"observed_map_generation_sequence\":1,\"phase_sequence\":2,\"phase_receipt_id\":");Q(b,ctx.Run.ToString("D")+"#map1#ready2");b.Append(",\"observer_mvid\":");Q(b,typeof(PB2AuthorityObserver).Module.ModuleVersionId.ToString("D"));
        b.Append(",\"game_mvid\":");Q(b,GameModule);b.Append(",\"api_mvid\":");Q(b,ApiModule);b.Append(",\"version_mvid\":");Q(b,VersionModule);b.Append(",\"mirror_mvid\":");Q(b,MirrorModule);b.Append(",\"platform\":");Q(b,Profile);
        b.Append(",\"registered_rooms\":").Append(ctx.RoomCount.ToString(CultureInfo.InvariantCulture)).Append(",\"active_roots\":").Append(ctx.Roots.Count.ToString(CultureInfo.InvariantCulture)).Append(",\"excluded\":").Append(ctx.Excluded.ToString(CultureInfo.InvariantCulture));
        b.Append(",\"complete_runtime\":false,\"independent_pair_admission\":false,\"authority\":\"HOLD\",\"modules\":[");
        for(int i=0;i<modules.Count;i++)
        {
            if(i!=0)b.Append(',');var m=modules[i];b.Append("{\"name\":");Q(b,m.Name);b.Append(",\"schema\":");Q(b,m.Schema);b.Append(",\"plan_sha256\":");Q(b,m.PlanSha);b.Append(",\"row_count\":").Append(m.Rows.Count.ToString(CultureInfo.InvariantCulture));b.Append(",\"rows_sha256\":");Q(b,m.Digest());b.Append(",\"columns\":[");
            for(int col=0;col<m.Columns.Length;col++){if(col!=0)b.Append(',');Q(b,m.Columns[col]);}
            b.Append("],\"rows\":[");
            for(int row=0;row<m.Rows.Count;row++)
            {
                if(row!=0)b.Append(',');b.Append('{');
                for(int col=0;col<m.Columns.Length;col++){if(col!=0)b.Append(',');Q(b,m.Columns[col]);b.Append(':');Q(b,m.Rows[row][col]);}
                b.Append('}');
            }
            b.Append("]}");
        }
        return b.Append("]}\n").ToString();
    }
    private static void Q(StringBuilder b,string value)
    {
        b.Append('"');foreach(char c in value){switch(c){case '"':b.Append("\\\"");break;case '\\':b.Append("\\\\");break;default:if(c<32)b.Append("\\u").Append(((int)c).ToString("x4",CultureInfo.InvariantCulture));else b.Append(c);break;}}b.Append('"');
    }
}
