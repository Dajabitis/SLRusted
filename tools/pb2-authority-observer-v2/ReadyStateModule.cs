using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using UnityEngine;

namespace SLRusted.Pb2Observations;

internal static class ReadyStateModule
{
    internal static AuthorityModuleResult Capture(AuthorityReadyContext ctx)
    {
            string plan = Environment.GetEnvironmentVariable("SLRUSTED_PB2_AUTHORITY_READY_PLAN") ?? "";
            if (!Path.IsPathRooted(plan) || Path.GetFullPath(plan) != plan || plan.StartsWith(@"\\", StringComparison.Ordinal) ||
                plan.StartsWith("//", StringComparison.Ordinal) || new FileInfo(plan).Length != 14135 ||
                (File.GetAttributes(plan) & FileAttributes.ReparsePoint) != 0)
                throw new InvalidDataException("A private exact target plan is required.");
            byte[] raw = File.ReadAllBytes(plan);
            using (var digest = System.Security.Cryptography.SHA256.Create())
            {
                if (BitConverter.ToString(digest.ComputeHash(raw)).Replace("-", "").ToLowerInvariant() != PlanHash)
                    throw new InvalidDataException("Not the 108 pinned ordinary Ready targets.");
            }
            string[] targets = new UTF8Encoding(false,true).GetString(raw).TrimEnd('\n').Split('\n');
            if (targets.Length != 108) throw new InvalidDataException("Invalid target count.");
            IReadOnlyList<GameObject> roots=ctx.Roots;
            var rows = new List<string>();
            foreach (string line in targets)
            {
                string[] fields = line.Split('\t');
                if (fields.Length != 8 || (fields[7] != "unique" && fields[7] != "ambiguous"))
                    throw new InvalidDataException("Invalid target.");
                string key=fields[0], family=fields[1], wantedRoot=fields[2];
                bool dual=family=="breakable" || family=="elevator";
                if (!dual && (family!="checkpoint" && family!="wallable" && family!="emergency" && family!="breakable_single" ||
                              fields[5]!="-" || fields[6]!="-" || fields[7]!="unique"))
                    throw new InvalidDataException("Invalid single owner target.");
                if (fields[7]=="ambiguous")
                {
                    rows.Add(Unknown(key+"\t-\t", "UNKNOWN_authored_collision"));
                    continue;
                }
                int matches=0;
                for(int n=0;n<roots.Count;n++)
                {
                    GameObject root=roots[n];
                    if(!ExactPath.MatchesRoot(root.name,wantedRoot)) continue;
                    matches++;
                    string prefix=key+"\t"+n.ToString(CultureInfo.InvariantCulture)+"\t";
                    string pa=Resolve(root.transform,fields[4],out Transform ownerA);
                    Transform ownerB=null;
                    string pb=dual ? Resolve(root.transform,fields[6],out ownerB) : "NOT_APPLICABLE";
                    if(pa!="present" || (dual && pb!="present"))
                    {
                        rows.Add(Unknown(prefix,"UNKNOWN_path_"+pa+"_"+pb));
                        continue;
                    }
                    if(!ownerA.gameObject.activeInHierarchy || (dual && !ownerB.gameObject.activeInHierarchy))
                    {
                        rows.Add(Unknown(prefix,"UNKNOWN_inactive_target"));
                        continue;
                    }
                    var a=ownerA.gameObject.GetComponents<Mirror.NetworkIdentity>();
                    var b=dual ? ownerB.gameObject.GetComponents<Mirror.NetworkIdentity>() : null;
                    // Only one exact known public component type per path; never enumerate unknown
                    // types, and never inspect a third identity or any payload/private state.
                    GameObject componentObject=(dual ? ownerB : ownerA).gameObject;
                    Mirror.NetworkBehaviour component=Known(componentObject,family);
                    if(a.Length!=1 || a[0]==null || component==null ||
                        (dual && (b.Length!=1 || b[0]==null || System.Object.ReferenceEquals(a[0],b[0]))))
                    {
                        rows.Add(Unknown(prefix,"UNKNOWN_nonunique_known_reference"));
                        continue;
                    }
                    ctx.ClaimKnownComponent(component);
                    var aa=a[0].NetworkBehaviours;
                    var bb=dual ? b[0].NetworkBehaviours : null;
                    if(aa==null || aa.Length==0 || aa.Length>1024 || (dual && (bb==null || bb.Length==0 || bb.Length>1024)))
                    {
                        rows.Add(Unknown(prefix,"UNKNOWN_owner_array_unavailable"));
                        continue;
                    }
                    int ai=Index(aa,component), bi=dual ? Index(bb,component) : -1;
                    if(ai==-2 || bi==-2)
                    {
                        rows.Add(Unknown(prefix,"UNKNOWN_repeated_reference"));
                        continue;
                    }
                    Mirror.NetworkIdentity effective=component.netIdentity;
                    string owner=effective==null ? "UNKNOWN_absent" :
                        System.Object.ReferenceEquals(effective,a[0]) ? (dual ? "parent" : "single") :
                        dual && System.Object.ReferenceEquals(effective,b[0]) ? "child" : "UNKNOWN_other_not_read";
                    int effectiveOrdinal=owner=="parent" || owner=="single" ? ai : owner=="child" ? bi : -1;
                    string membership=owner=="parent" || owner=="single" || owner=="child" ?
                        (effectiveOrdinal>=0 ? "present" : "absent") : "UNKNOWN";
                    string componentIndex="-", comparison="UNKNOWN_unbound_effective_owner";
                    // ComponentIndex independently qualified as public byte on both exact stock
                    // assemblies. Read only on a bound effective owner; actual array ordinal
                    // is independently enumerated by reference. Never substitute one for other.
                    string state="UNKNOWN_unbound_effective_owner\t-\t-\t-\t-\t-\t-\t-";
                    if(membership=="present")
                    {
                        byte actualIndex=component.ComponentIndex;
                        componentIndex=actualIndex.ToString(CultureInfo.InvariantCulture);
                        comparison=actualIndex==effectiveOrdinal ? "matches_ordinal" : "mismatch_ordinal_HOLD";
                        // Preserve real mismatch but do not read state under ambiguous index binding.
                        state=comparison=="matches_ordinal" ? ReadState(component,family) : "UNKNOWN_component_index_mismatch\t-\t-\t-\t-\t-\t-\t-";
                    }
                    rows.Add(prefix+"observed_reference\t"+ai.ToString(CultureInfo.InvariantCulture)+"\t"+
                        (dual ? bi.ToString(CultureInfo.InvariantCulture) : "NOT_APPLICABLE")+"\t"+owner+"\t"+membership+"\t"+
                        componentIndex+"\t"+comparison+"\t"+state);
                }
                if(matches==0) rows.Add(Unknown(key+"\t-\t","UNKNOWN_no_matching_loaded_registered_room"));
            }
            rows.Sort(StringComparer.Ordinal);
            var structured=new List<string[]>();
            foreach(string row in rows) structured.Add(row.Split('\t'));
            return new AuthorityModuleResult("IdentityInitialState","pb2-ready-ordinary-combined-state-v2",PlanHash,
                "plan_component_key\tloaded_room_ordinal\toutcome\towner_a_array_index\towner_b_array_index\teffective_owner_ref\teffective_owner_array_membership\tcomponent_index_u8\tindex_comparison\tstate_status\ttarget_state_bool\tactive_locks_u16\tdoor_id_u8\tbreakable_is_destroyed_public\tcheckpoint_sequence_public_enum_number\twallable_bitmask_public_byte\temergency_engaged_public_bool".Split('\t'),structured);
    }

    private static string Unknown(string prefix,string reason) => prefix+reason+"\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-";
    private static string Bool(bool val)=>val ? "1" : "0";
    private static T Only<T>(GameObject go) where T:Mirror.NetworkBehaviour
    {var items=go.GetComponents<T>();return items.Length==1 ? items[0] : null;}
    private static Mirror.NetworkBehaviour Known(GameObject go,string family)
    {
        switch(family)
        {
            case "breakable": return Only<Interactables.Interobjects.BreakableDoor>(go);
            case "breakable_single":
                var door=Only<Interactables.Interobjects.BreakableDoor>(go);
                return door!=null && door.GetType()==typeof(Interactables.Interobjects.BreakableDoor) ? door : null;
            case "elevator": return Only<Interactables.Interobjects.ElevatorDoor>(go);
            case "checkpoint": return Only<Interactables.Interobjects.CheckpointDoor>(go);
            case "wallable": return Only<MapGeneration.RoomConnectors.WallableSmallNodeRoomConnector>(go);
            case "emergency": return Only<MapGeneration.Distributors.EmergencyGenerator>(go);
            default: throw new InvalidDataException("Unknown target family.");
        }
    }
    private static string ReadState(Mirror.NetworkBehaviour component,string family)
    {
        const string NA="NOT_APPLICABLE";
        string target=NA,locks=NA,doorId=NA,destroyed=NA,sequence=NA,bitmask=NA,engaged=NA;
        if(family=="breakable" || family=="elevator" || family=="breakable_single")
        {
            var door=(Interactables.Interobjects.DoorUtils.DoorVariant)component;
            target=Bool(door.TargetState);locks=door.ActiveLocks.ToString(CultureInfo.InvariantCulture);doorId=door.DoorId.ToString(CultureInfo.InvariantCulture);
            if(family=="breakable" || family=="breakable_single") destroyed=Bool(((Interactables.Interobjects.BreakableDoor)component).IsDestroyed);
        }
        else if(family=="checkpoint")
            // Exact public gameplay enum numeric value, not literal private/wire byte or enum member table.
            sequence=Convert.ToInt64(((Interactables.Interobjects.CheckpointDoor)component).CurSequence,CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture);
        else if(family=="wallable")
            bitmask=((MapGeneration.RoomConnectors.WallableSmallNodeRoomConnector)component).Network_syncBitmask.ToString(CultureInfo.InvariantCulture);
        else if(family=="emergency")
            // Gameplay alias only. Neither literal flags nor time wire/state is implied.
            engaged=Bool(((MapGeneration.Distributors.EmergencyGenerator)component).Engaged);
        else throw new InvalidDataException("Unknown public state family.");
        return "observed_public_state\t"+target+"\t"+locks+"\t"+doorId+"\t"+destroyed+"\t"+sequence+"\t"+bitmask+"\t"+engaged;
    }
    private static string Resolve(Transform root,string path,out Transform node)=>ExactPath.Resolve(root,path,t=>t.childCount,(t,i)=>t.GetChild(i),t=>t.name,out node);
    private static int Index(Mirror.NetworkBehaviour[] slots,Mirror.NetworkBehaviour target)
    {int position=-1;for(int i=0;i<slots.Length;i++) if(System.Object.ReferenceEquals(slots[i],target)){if(position!=-1)return -2;position=i;}return position;}
    private const string PlanHash="230df8b509d4cf6bf1e73b524e8a23b352718f2e180a46972b1e24eb072d24c4";
}
