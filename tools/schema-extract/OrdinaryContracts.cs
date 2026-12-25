using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Serialization;
using Mono.Cecil;
using Mono.Cecil.Cil;

// A closed, revision-qualified projection, NOT a schema accepted by SLRusted.
internal static partial class OrdinaryContracts
{
    const string Door = "Interactables.Interobjects.DoorUtils.DoorVariant", Flags = "Interactables.Interobjects.DoorUtils.DoorPermissionFlags",
        Generator = "MapGeneration.Distributors.EmergencyGenerator", GeneratorBase = "MapGeneration.Distributors.GeneratorBase",
        Structure = "MapGeneration.Distributors.SpawnableStructure", Network = "Mirror.NetworkBehaviour", Generated = "Mirror.GeneratedNetworkCode";
    const string Seed = "MapGeneration.SeedSynchronizer/SeedMessage", Influence = "Respawning.InfluenceUpdateMessage", Faction = "PlayerRoles.Faction",
        Flash = "InventorySystem.Items.ToggleableLights.FlashlightNetworkHandler/FlashlightMessage", Radio = "InventorySystem.Items.Radio.RadioStatusMessage",
        FlashOwner = "InventorySystem.Items.ToggleableLights.FlashlightNetworkHandler", RadioOwner = "InventorySystem.Items.Radio.RadioMessages";
    static string Clr(string cecilName) => cecilName.Replace('/', '+');
    static readonly string[] Messages = ["DisplayKit.Messages.CanvasVisibilityMessage", "DisplayKit.Messages.DestroyCanvasMessage",
        "LightContainmentZoneDecontamination.DecontaminationElapsedMessage", Seed, Influence, Flash, Radio,
        "LightContainmentZoneDecontamination.DecontaminationAnnouncementMessage","PlayerRoles.FirstPersonControl.NetworkMessages.FpcRotationOverrideMessage",
        "DisplayKit.Messages.CanvasConstructedMessage", "Effects.Outlines.OutlineRemoveMessage", "Escape/EscapeMessage",
        "InventorySystem.Items.Usables.Scp1576.Scp1576SpectatorWarningHandler/SpectatorWarningMessage",
        "NetworkSceneManagement.ServerSceneProgressSynchronizer/ServerSceneMessage",
        "PlayerRoles.PlayableScps.HumeShield.DynamicHumeShieldController/ShieldBreakMessage",
        "PlayerRoles.Spectating.SpectatorNetworking/SpectatedNetIdSyncMessage",
        "DisplayKit.Messages.AddElementMessage", "DisplayKit.Messages.RemoveElementMessage", "DisplayKit.Messages.UpdateCanvasMessage",
        "InventorySystem.Items.Usables.Scp244.Hypothermia.HumeShieldSubEffect/HumeBlockMsg",
        "PlayerRoles.PlayableScps.Scp049.Zombies.ZombieConfirmationBox/ScpReviveBlockMessage"];
    // Exact Wave18 public, direct ordinary declarations independently matched on both stock platforms.
    // Do not infer public eligibility from the wider catalog's registered writer or field shape.
    static readonly Dictionary<string,string[]> Wave18Public = new(StringComparer.Ordinal)
    {
        ["InventorySystem.Items.Usables.Scp1576.Scp1576SpectatorWarningHandler/SpectatorWarningMessage"]=["IsStop:System.Boolean"],
        ["NetworkSceneManagement.ServerSceneProgressSynchronizer/ServerSceneMessage"]=["LoadProgress:System.Byte"],
        ["PlayerRoles.PlayableScps.HumeShield.DynamicHumeShieldController/ShieldBreakMessage"]=["TargetNetId:System.UInt32"],
        ["PlayerRoles.Spectating.SpectatorNetworking/SpectatedNetIdSyncMessage"]=["NetId:System.UInt32"],
    };
    static readonly HashSet<string> Primitive = new(StringComparer.Ordinal) { "System.Double","System.Boolean","System.UInt16","System.Byte","System.Single","System.Int16","System.Int32","System.SByte","System.UInt32","System.String" };
    static readonly (string Platform,string Game,string Mirror,string Unity)[] Pins = [
        ("linux-x64","29352835DBF07B47942E42EBBA014D81FF4EA1BAB73517FB4A803A3D8AA077DB","319C9A576425AD890488CF53D670D77E6C46EA6106A374FA75F7E9AA2BFF941E","727FDE30763D4F96161B21358EE050DB79F5A6273884EA59F72D4DB88A3260D7"),
        ("windows-x64","06DDFA991973E17487E5382D1010C524A4D0E4200EBCE5D5A4064C8EE470E0F2","575C65FB0915C23CC5BA0A33FC3940340AAB01B655CA213A8E58CBD88B829DD1","2A208074A2131E4C376DECA069ECDD7CD16387658BD3CDD0B04BF9021786FB10") ];
    static void Check(bool ok,string reason) { if(!ok) throw new InvalidDataException(reason); }
    static string Key(MethodReference m)=>m.DeclaringType.FullName+"::"+m.Name;
    static TypeDefinition Type(ModuleDefinition m,string name)=>m.GetType(name)??throw new InvalidDataException("missing ordinary type "+name);
    static string Digest(byte[] bytes)=>Convert.ToHexString(SHA256.HashData(bytes));
    public static int Run(string managed,string path, Func<string,int> protocolId, Func<FieldDefinition,bool> sync,
        Func<MethodDefinition,List<WriteStep>> steps, Func<TypeDefinition,Dictionary<string,object?>> initializers)
    {
        path=Path.GetFullPath(path);
        Check(Path.GetFileName(path)=="ordinary-contracts.json" && !File.Exists(path),"output must be a new ordinary-contracts.json");
        var gameBytes=File.ReadAllBytes(Path.Combine(managed,"Northwood.SCPSL.dll"));
        var mirrorBytes=File.ReadAllBytes(Path.Combine(managed,"Mirror.dll"));
        var unityBytes=File.ReadAllBytes(Path.Combine(managed,"UnityEngine.CoreModule.dll"));
        var gsha=Digest(gameBytes);var msha=Digest(mirrorBytes);var usha=Digest(unityBytes);
        var pin=Pins.SingleOrDefault(p=>p.Game==gsha && p.Mirror==msha && p.Unity==usha);
        Check(pin.Platform!=null,"unqualified or mixed stock build/platform");
        var legacyBytes=File.ReadAllBytes(Path.Combine(managed,"Assembly-CSharp.dll"));
        var lsha=Digest(legacyBytes);
        Check(lsha==(pin.Platform=="linux-x64"
            ?"FB2EAAC5D9E63D17AEA769E0EB8DD1807F16FE505F7C76E9B446EF7ECD9A217C"
            :"8391ED6C2908040FECF4438E8EF01030DBD168C4A24CDAFCF6DEB11AB8521356"),
            "mixed legacy component module");
        using var lstream=new MemoryStream(legacyBytes,false);
        using var legacy=ModuleDefinition.ReadModule(lstream);
        using var gstream=new MemoryStream(gameBytes,false);using var mstream=new MemoryStream(mirrorBytes,false);
        using var game=ModuleDefinition.ReadModule(gstream);using var mirror=ModuleDefinition.ReadModule(mstream);
        using var ustream=new MemoryStream(unityBytes,false);using var unity=ModuleDefinition.ReadModule(ustream);
        // Gate these four exact known ordinary types before looking at their registered writer bodies.
        foreach(var (n,expectedFields) in Wave18Public)
        {
            var t=Type(game,n);
            Check(Messages.Contains(n) && t.IsNestedPublic && t.DeclaringType is TypeDefinition owner &&
                owner.IsPublic && owner.DeclaringType==null && t.IsValueType && !t.HasGenericParameters &&
                t.Interfaces.Any(i=>i.InterfaceType.FullName=="Mirror.NetworkMessage"),"unqualified public ordinary message: "+n);
            var fields=t.Fields.Where(f=>!f.IsStatic).ToArray();
            Check(fields.Length>0 && fields.All(f=>f.IsPublic),"nonpublic ordinary instance field: "+n);
            Check(fields.Select(f=>f.Name+":"+f.FieldType.FullName).SequenceEqual(expectedFields) &&
                fields.All(f=>Primitive.Contains(f.FieldType.FullName)),"public ordinary declaration changed: "+n);
        }
        // Wave19: separate exact empty declaration gate, before any writer body.
        foreach(var n in Wave19EmptyGenerated.Keys) CheckEmptyOrdinaryDeclaration(n,Type(game,n));
        var wave19Registered=new HashSet<string>(StringComparer.Ordinal);
        var selected=Primitive.Append("System.Byte[]").Append("Mirror.NetworkIdentity").Concat(ResourceWriters.Keys).Append(PickupInfo).Append(Segment).Append(Warhead).Append(NullablePosition).Concat(Records).Concat(Messages).Concat(Enums).Concat(Blittable.Keys).ToHashSet(StringComparer.Ordinal);
        var messageWriters=new Dictionary<string,string>(StringComparer.Ordinal);
        var writerDefs=new Dictionary<string,MethodReference>(StringComparer.Ordinal);
        var writers=new SortedDictionary<string,string>(StringComparer.Ordinal);
        foreach(var mod in new[]{mirror,game})
        {
            var init=Type(mod,Generated).Methods.Single(m=>m.Name=="InitReadWriters");
            var seen=new HashSet<string>();
            foreach(var ins in init.Body.Instructions)
            {
                if(ins.OpCode!=OpCodes.Stsfld||ins.Operand is not FieldReference fld||fld.DeclaringType is not GenericInstanceType gen||
                   gen.ElementType.FullName!="Mirror.Writer`1")continue;
                string t=gen.GenericArguments[0].FullName;
                if(!selected.Contains(t) && !MessageTypes.Contains(t))continue;
                Check(fld.Name=="write" && seen.Add(t) && ins.Previous?.OpCode==OpCodes.Newobj && ins.Previous.Previous?.OpCode==OpCodes.Ldftn,"unrecognized writer registration: "+t);
                var w=(MethodReference)ins.Previous!.Previous!.Operand;
                Check(w.Parameters.Count==2 && !w.HasThis && w.ReturnType.FullName=="System.Void" && w.Parameters[0].ParameterType.FullName=="Mirror.NetworkWriter" && w.Parameters[1].ParameterType.FullName==t,"unexpected writer signature: "+t);
                if(MessageTypes.Contains(t))
                {
                    Check(!messageWriters.TryGetValue(t,out var registered) || registered==Key(w),"conflicting message registration: "+t);
                    messageWriters[t]=Key(w);
                }
                if(!selected.Contains(t))continue;
                if(Wave19EmptyGenerated.ContainsKey(t)) RecordEmptyOrdinaryRegistration(t,w,wave19Registered,mod,game,mirror,Type(game,t));
                var owner=ResourceWriters.TryGetValue(t,out var resource)?resource.Owner:(Primitive.Contains(t)||Blittable.ContainsKey(t))?"Mirror.NetworkWriterExtensions":t switch { "System.Byte[]" or "Mirror.NetworkIdentity"=>"Mirror.NetworkWriterExtensions", PickupInfo=>PickupInfo+"Serializer", Segment=>"Mirror.NetworkWriterExtensions", Warhead=>"AlphaWarheadSyncInfoSerializer", NullablePosition=>"Mirror.NetworkWriterExtensions", ConfigSync+"/AmmoLimit"=>"AmmoLimitSerializer", Flash=>FlashOwner, Radio=>RadioOwner, _=>Generated };
                Check((t!=Records[0] || w.Name=="WriteAmmoLimit") && (t!=Flash || w.Name=="Serialize") && (t!=Radio || w.Name=="WriteRadioStatusMessage"),"unqualified custom registration: "+t);
                Check(w.DeclaringType.FullName==owner && (!writers.TryGetValue(t,out var prior)||prior==Key(w)),"conflicting writer: "+t);
                writers[t]=Key(w);writerDefs[t]=w;
            }
        }
        CheckEmptyOrdinaryRegistrationSet(wave19Registered);
        Check(selected.SetEquals(writers.Keys),"ordinary registered writer closure incomplete: "+string.Join(",",selected.Except(writers.Keys)));
        var generated=new SortedDictionary<string,List<WriteStep>>(StringComparer.Ordinal);
        // Keep custom serialization evidence separate from Weaver-generated bodies.
        var custom=new SortedDictionary<string,List<WriteStep>>(StringComparer.Ordinal);
        foreach(var t in Messages.Concat(Records).Concat(Enums.Order(StringComparer.Ordinal)))
        {
            var target=Type(t.StartsWith("UnityEngine.",StringComparison.Ordinal)?unity:game,t);var w=Type(game,writerDefs[t].DeclaringType.FullName).Methods.Single(m=>m.FullName==writerDefs[t].FullName);
            if(Wave19EmptyGenerated.ContainsKey(t))
            {
                // The exact approved public direct generated method must have no
                // instructions beyond Ret (ignoring Nop), locals, or handlers.
                // This is writer-body evidence, not reader/payload/runtime closure.
                CheckEmptyOrdinaryWriter(t,w,game,mirror,target);
                generated.Add(Clr(t),[]);
                continue;
            }
            if(t==Radio)
            {
                var wrap=w.Body.Instructions.Where(i=>i.OpCode!=OpCodes.Nop).ToArray();
                Check(wrap.Select(i=>i.OpCode).SequenceEqual(new[]{OpCodes.Ldarga_S,OpCodes.Ldarg_0,OpCodes.Call,OpCodes.Ret})
                    && wrap[0].Operand is ParameterDefinition mp && mp.Index==1 && wrap[2].Operand is MethodReference wr &&
                    wr.FullName=="System.Void "+Radio+"::Serialize(Mirror.NetworkWriter)","unexpected radio wrapper");
                w=target.Methods.Single(m=>m.FullName==((MethodReference)wrap[2].Operand).FullName);
            }
            var ins=w.Body.Instructions.Where(i=>i.OpCode!=OpCodes.Nop).ToArray();
            int pos=0; Instruction Next(OpCode op){Check(pos<ins.Length && ins[pos].OpCode==op,"unrecognized ordinary writer layout: "+t);return ins[pos++];}
            if(Enums.Contains(t)) {Check(target.IsEnum,"gameplay field not an enum");var baseType=target.Fields.Single(f=>f.Name=="value__").FieldType.FullName;
                Next(OpCodes.Ldarg_0);Next(OpCodes.Ldarg_1);var call=(MethodReference)Next(OpCodes.Call).Operand;
                Check(Primitive.Contains(baseType)&&call.FullName==writerDefs[baseType].FullName,"door flag writer mismatch");}
            else
            {
                var fields=target.Fields.Where(f=>!f.IsStatic).ToArray();Check(fields.Length>0,"empty message "+t);
                foreach(var f in fields){
                    Next(t==Radio?OpCodes.Ldarg_1:OpCodes.Ldarg_0);Next(t==Radio?OpCodes.Ldarg_0:OpCodes.Ldarg_1);
                    var field=(FieldReference)Next(OpCodes.Ldfld).Operand;
                    bool ammoType=t==Records[0] && f.Name=="AmmoType";
                    if(ammoType)Next(OpCodes.Conv_U1);
                    bool byteInstance=ammoType || (t==Radio && f.Name=="Battery");
                    var call=(MethodReference)Next(byteInstance?OpCodes.Callvirt:OpCodes.Call).Operand;
                    string ft=f.FieldType.FullName;
                    if(t==Radio && f.Name=="Range"){
                        Check(ft==RadioOwner+"/RadioRangeLevel" && Type(game,ft).IsEnum,"unexpected radio range");
                        ft=Type(game,ft).Fields.Single(x=>x.Name=="value__").FieldType.FullName;Check(ft=="System.SByte","unexpected radio enum primitive");}
                    Check(f.IsPublic && field.FullName==f.FullName && (Primitive.Contains(ft)||Enums.Contains(ft)||Blittable.ContainsKey(ft)||(t==CommandData && ft=="System.String[]")) &&
                        (byteInstance ? ft==(ammoType?"InventorySystem.Items.ItemType":"System.Byte") && call.FullName=="System.Void Mirror.NetworkWriter::WriteByte(System.Byte)" :
                        call.FullName==writerDefs[ft].FullName),"nonordinary or unresolved message writer: "+t);}
            }
            Next(OpCodes.Ret);Check(pos==ins.Length,"trailing writer instructions: "+t);(t==Flash||t==Radio||t==Records[0]?custom:generated).Add(Clr(t),steps(w));
        }
        var idGetter=Type(mirror,"Mirror.NetworkMessageId`1").Methods.Single(m=>m.IsConstructor && m.IsStatic);
        var idBody=idGetter.Body.Instructions.Where(i=>i.OpCode!=OpCodes.Nop).ToArray();
        Check(idBody.Select(i=>i.OpCode).SequenceEqual(new[]{OpCodes.Ldtoken,OpCodes.Call,OpCodes.Callvirt,OpCodes.Call,OpCodes.Conv_U2,OpCodes.Stsfld,OpCodes.Ret})
            && idBody[2].Operand is MethodReference nf && Key(nf)=="System.Type::get_FullName" && idBody[3].Operand is MethodReference hash &&
            Key(hash)=="Mirror.Extensions::GetStableHashCode","unqualified ordinary message ID convention");
        var msgs=Messages.Select(n=>{var t=Type(game,n);Check(t.IsValueType && t.Interfaces.Any(i=>i.InterfaceType.FullName=="Mirror.NetworkMessage"),"not a Mirror.NetworkMessage: "+n);
            return new MessageInfo{Name=Clr(n),Assembly=game.Assembly.Name.Name,Id=unchecked((ushort)protocolId(Clr(n))),Writer=writers[n],WriteSteps=generated.GetValueOrDefault(Clr(n))??custom[Clr(n)],Fields=t.Fields.Where(f=>!f.IsStatic).Select(f=>new FieldInfo(f.Name,Clr(f.FieldType.FullName))).ToList()};}).ToList();
        Check(msgs.Select(m=>m.Id).Distinct().Count()==msgs.Count,"scoped message ID collision");
        var catalog=MessageCatalog(game,mirror,protocolId,messageWriters);
        var dispatch=ResourceDispatch(game,writerDefs);
        var pickups=PickupWriters(game,mirror,writerDefs);
        var conditional=SceneWriters(game,mirror,writerDefs);
        var layouts=Blittable.Keys.ToDictionary(n=>n,n=>QualifyLayout(n,unity,mirror,writerDefs[n]));
        var acceptedRpcs=new HashSet<string>(StringComparer.Ordinal);var beh=new List<BehaviourInfo>();
        foreach(var (n,b) in Bases.OrderBy(p=>p.Key,StringComparer.Ordinal))
        {
            var t=Type(n=="SqueakSpawner"?legacy:game,n);Check(t.BaseType.FullName==b,"unexpected ordinary base "+n);
            var entry=new BehaviourInfo{Name=n,Assembly=t.Module.Assembly.Name.Name,Base=b,IsAbstract=t.IsAbstract,
                OverridesOnSerialize=t.Methods.Any(m=>m.IsVirtual && m.Name=="OnSerialize"), OverridesSerializeSyncVars=t.Methods.Any(m=>m.IsVirtual && m.Name=="SerializeSyncVars")};
            int off=0;for(string p=b;p!=Network;p=Bases[p])off+=Type(game,p).Fields.Count(sync);
            if(Services.Contains(n))Check(!t.Fields.Any(f=>f.FieldType.FullName.StartsWith("Mirror.Sync",StringComparison.Ordinal)), "unreviewed service collection");
            var collections=Collections.GetValueOrDefault(n) ?? [];
            var defaults=Services.Contains(n)?new Dictionary<string,object?>():initializers(t);
            foreach(var f in t.Fields.Where(sync))
            {
                Check(off<64 && (ResourceWriters.ContainsKey(f.FieldType.FullName)||f.FieldType.FullName is ItemId or PickupInfo or Warhead or NullablePosition || Primitive.Contains(f.FieldType.FullName)||Enums.Contains(f.FieldType.FullName)||Blittable.ContainsKey(f.FieldType.FullName)) && writers.ContainsKey(f.FieldType.FullName),"unsupported SyncVar "+f.FullName);
                var hook=f.CustomAttributes.Single(a=>a.AttributeType.FullName=="Mirror.SyncVarAttribute").Fields.FirstOrDefault(a=>a.Name=="hook").Argument.Value as string;
                entry.SyncVars.Add(new SyncVarInfo(f.Name,Clr(f.FieldType.FullName),hook,1UL<<off++,defaults.GetValueOrDefault(f.Name)));
            }
            foreach(var ctor in t.Methods.Where(m=>m.IsConstructor && m.HasBody && (!Services.Contains(n) || m.IsStatic)))
                foreach(var i in ctor.Body.Instructions)
                {
                    if(i.Operand is not MethodReference call || (i.OpCode!=OpCodes.Call && i.OpCode!=OpCodes.Callvirt))continue;
                    if(call.Name=="InitSyncObject")
                    {
                        int index=entry.SyncObjects.Count;
                        Check(index<collections.Length && call.DeclaringType.FullName==Network &&
                            i.Previous?.OpCode==OpCodes.Ldfld && i.Previous.Operand is FieldReference,
                            "unreviewed SyncObject: "+n);
                        var field=(FieldReference)i.Previous!.Operand;
                        var (name,args)=collections[index];
                        var container=args.Length==1?"Mirror.SyncList`1":"Mirror.SyncDictionary`2";
                        Check(field.DeclaringType.FullName==n && field.Name==name &&
                            field.FieldType.FullName==container+"<"+string.Join(",",args)+">" && args.All(writers.ContainsKey),
                            "unexpected sync collection registration: "+n);
                        entry.SyncObjects.Add(new FieldInfo(field.Name,Clr(field.FieldType.FullName)));
                        continue;
                    }
                    if(call.DeclaringType.FullName!="Mirror.RemoteCalls.RemoteProcedureCalls")continue;
                    bool command=call.Name=="RegisterCommand";
                    var sigIns=i.Previous?.Previous?.Previous?.Previous;
                    if(command)
                    {
                        Check(i.Previous?.OpCode==OpCodes.Ldc_I4_1,"unexpected command authority: "+n);
                        sigIns=sigIns?.Previous;
                    }
                    Check((command || call.Name=="RegisterRpc") && sigIns?.OpCode==OpCodes.Ldstr &&
                        sigIns.Operand is string,"unreviewed registration: "+n);
                    var sig=(string)sigIns!.Operand;
                    Check(Rpcs.Contains(sig) && acceptedRpcs.Add(sig),"unreviewed/duplicate ordinary RPC: "+sig);
                    var rpc=t.Methods.Single(m=>m.FullName==sig);
                    bool targeted=rpc.CustomAttributes.Any(a=>a.AttributeType.FullName=="Mirror.TargetRpcAttribute");
                    string kind=command?"Command":targeted?"TargetRpc":"ClientRpc";
                    bool connection=targeted && rpc.Parameters.FirstOrDefault()?.ParameterType.FullName=="Mirror.NetworkConnection";
                    Check(rpc.CustomAttributes.Any(a=>a.AttributeType.FullName=="Mirror."+kind+"Attribute") &&
                        rpc.Parameters.Skip(connection?1:0).All(q=>writers.ContainsKey(q.ParameterType.FullName)),
                        "unbound ordinary RPC "+sig);
                    entry.RemoteCalls.Add(new RemoteCallInfo{Kind=kind,Signature=sig,
                        RequiresAuthority=command?true:null,Hash=unchecked((ushort)protocolId(sig))});
                }
            Check(entry.SyncObjects.Count==collections.Length,"missing sync collection: "+n);
            beh.Add(entry);
        }
        Check(beh.Single(x=>x.Name==Door).SyncVars.Any(v=>v.Name=="DoorId") && beh.Single(x=>x.Name==Door).SyncVars.Any(v=>v.Name=="ActiveLocks") &&
              beh.Single(x=>x.Name==GeneratorBase).SyncVars.Any(v=>v.Name=="_totalActivationTime") && beh.Single(x=>x.Name==GeneratorBase).SyncVars.Any(v=>v.Name=="_syncTime")
              && acceptedRpcs.SetEquals(Rpcs),"Rust-consumed door/generator contract missing");
        var report=new { format="slrusted-ordinary-contracts-v1", complete_runtime=false, scope="ordinary-room-cohort-and-selected-messages", build_id=27538155, platform=pin.Platform,
            inputs=new[]{new {name=legacy.Name,sha256=lsha,mvid=legacy.Mvid},new {name=game.Name,sha256=gsha,mvid=game.Mvid},new{name=mirror.Name,sha256=msha,mvid=mirror.Mvid},new{name=unity.Name,sha256=usha,mvid=unity.Mvid}},
            message_catalog=catalog, resource_writer_dispatch=dispatch, pickup_writer_evidence=pickups, scene_writer_evidence=conditional, ordinary_layouts=layouts, custom_writer_evidence=custom, contracts=new{ messages=msgs, behaviours=beh, writers=writers.ToDictionary(k=>Clr(k.Key),k=>k.Value), generated_writers=generated }};
        var json=JsonSerializer.SerializeToUtf8Bytes(report,new JsonSerializerOptions{PropertyNamingPolicy=JsonNamingPolicy.SnakeCaseLower,
            DefaultIgnoreCondition=JsonIgnoreCondition.WhenWritingNull,WriteIndented=true});
        using var output=new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.None);output.Write(json);
        Console.WriteLine($"ordinary contracts {pin.Platform} {msgs.Count} messages, {beh.Count} behaviours, {writers.Count} writers, {generated.Count} generated writers; partial only");
        return 0;
    }
}
