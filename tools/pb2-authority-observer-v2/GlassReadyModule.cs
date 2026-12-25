using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using MapGeneration.Spawnables;
using UnityEngine;
using Window=LabApi.Features.Wrappers.Window;

namespace SLRusted.Pb2Observations;

// Dormant pending exact public Window.Get declaration, exact-stock compile and independent source review.
// A gameplay wrapper state sample is not a private field, serialized initial state, or wire proof.
internal static class GlassReadyModule
{
    internal const string Name="GlassPublicState", Schema="pb2-ready-glass-public-state-v1";
    internal const string PlanHash="148eeb1d8cb12ac113829d3dc7839db04e1aaf22f659dcc6e9113737ec8ab36d";
    internal const int TargetCount=33;
    private static readonly string[] Columns="plan_component_key\tloaded_room_ordinal\toutcome\towner_array_ordinal\teffective_owner_ref\teffective_owner_array_membership\tcomponent_index_u8\tindex_comparison\tstate_status\tpublic_wrapper_reference\tis_broken_public_bool\thealth_public_f32_bits_hex".Split('\t');

    internal static AuthorityModuleResult Capture(AuthorityReadyContext ctx)
    {
        string plan=Environment.GetEnvironmentVariable("SLRUSTED_PB2_AUTHORITY_GLASS_PLAN")??"";
        if(!Path.IsPathRooted(plan)||Path.GetFullPath(plan)!=plan||plan.StartsWith(@"\\",StringComparison.Ordinal)||plan.StartsWith("//",StringComparison.Ordinal)||
            !File.Exists(plan)||new FileInfo(plan).Length!=3386||(File.GetAttributes(plan)&FileAttributes.ReparsePoint)!=0)
            throw new InvalidDataException("Exact private glass target plan required.");
        byte[] raw=File.ReadAllBytes(plan);
        using(var sha=SHA256.Create()) if(BitConverter.ToString(sha.ComputeHash(raw)).Replace("-","").ToLowerInvariant()!=PlanHash)
            throw new InvalidDataException("Wrong exact glass target plan.");
        string[] lines=new UTF8Encoding(false,true).GetString(raw).TrimEnd('\n').Split('\n');
        if(lines.Length!=TargetCount)throw new InvalidDataException("Wrong glass target count.");
        var rows=new List<string[]>();var keys=new Dictionary<string,bool>(StringComparer.Ordinal);
        foreach(string line in lines)
        {
            string[] f=line.Split('\t');if(f.Length!=4||keys.ContainsKey(f[0])||String.IsNullOrEmpty(f[1])||String.IsNullOrEmpty(f[2])||String.IsNullOrEmpty(f[3]))throw new InvalidDataException("Invalid exact glass target.");
            string key=f[0];keys.Add(key,true);int room=-1,matches=0;
            for(int i=0;i<ctx.Roots.Count;i++)if(ExactPath.MatchesRoot(ctx.Roots[i].name,f[1])){room=i;matches++;}
            if(matches!=1){rows.Add(Unknown(key,"-",matches==0?"UNKNOWN_no_matching_loaded_registered_room":"UNKNOWN_nonunique_loaded_registered_room"));continue;}
            string roomToken=room.ToString(CultureInfo.InvariantCulture);Transform node;
            string resolve=ExactPath.Resolve(ctx.Roots[room].transform,f[3],t=>t.childCount,(t,i)=>t.GetChild(i),t=>t.name,out node);
            if(resolve!="present"||node==null){rows.Add(Unknown(key,roomToken,"UNKNOWN_path_not_unique_or_absent"));continue;}
            if(!node.gameObject.activeInHierarchy){rows.Add(Unknown(key,roomToken,"UNKNOWN_inactive_target"));continue;}
            var identities=node.gameObject.GetComponents<Mirror.NetworkIdentity>();
            var glasses=node.gameObject.GetComponents<BreakableGlass>();
            if(identities.Length!=1||identities[0]==null||glasses.Length!=1||glasses[0]==null||glasses[0].GetType()!=typeof(BreakableGlass))
            {rows.Add(Unknown(key,roomToken,"UNKNOWN_nonunique_known_reference"));continue;}
            var glass=glasses[0];if(!glass.isActiveAndEnabled){rows.Add(Unknown(key,roomToken,"UNKNOWN_inactive_target"));continue;}
            ctx.ClaimKnownComponent(glass);
            Mirror.NetworkIdentity owner=identities[0];var slots=owner.NetworkBehaviours;
            if(slots==null||slots.Length==0||slots.Length>1024){rows.Add(Unknown(key,roomToken,"UNKNOWN_owner_array_unavailable"));continue;}
            int ordinal=-1;bool repeated=false;
            for(int i=0;i<slots.Length;i++)if(System.Object.ReferenceEquals(slots[i],glass)){if(ordinal>=0){repeated=true;break;}ordinal=i;}
            if(repeated){rows.Add(Unknown(key,roomToken,"UNKNOWN_repeated_reference"));continue;}
            var effective=glass.netIdentity;
            string effectiveOwner=effective==null?"UNKNOWN_absent":System.Object.ReferenceEquals(effective,owner)?"single":"UNKNOWN_other_not_read";
            string membership=effectiveOwner=="single"?(ordinal>=0?"present":"absent"):"UNKNOWN";
            string index="-",comparison="UNKNOWN_unbound_effective_owner",state="UNKNOWN_unbound_effective_owner",wrapperRef="-",broken="-",health="-";
            if(membership=="present")
            {
                byte actualIndex=glass.ComponentIndex;index=actualIndex.ToString(CultureInfo.InvariantCulture);
                comparison=actualIndex==ordinal?"matches_ordinal":"mismatch_ordinal_HOLD";
                state="UNKNOWN_component_index_mismatch";
                if(comparison=="matches_ordinal")
                {
                    // Documented official API Get returns (or materializes) only a framework wrapper.
                    // No game mutation or cache-membership claim; never use any private field or fallback lookup.
                    Window w=Window.Get(glass);
                    if(w==null||w.Base==null||!System.Object.ReferenceEquals(w.Base,glass))
                    {state="UNKNOWN_public_wrapper_reference";wrapperRef="mismatch_or_absent";}
                    else
                    {
                        wrapperRef="same_typed_reference";float h=w.Health;
                        if(float.IsNaN(h)||float.IsInfinity(h))state="UNKNOWN_nonfinite_public_health";
                        else
                        {
                            state="observed_public_state";broken=w.IsBroken?"1":"0";
                            health=BitConverter.ToUInt32(BitConverter.GetBytes(h),0).ToString("x8",CultureInfo.InvariantCulture);
                        }
                    }
                }
            }
            rows.Add(new[]{key,roomToken,"observed_reference",ordinal.ToString(CultureInfo.InvariantCulture),effectiveOwner,membership,index,comparison,state,wrapperRef,broken,health});
        }
        if(rows.Count!=TargetCount)throw new InvalidDataException("Glass result does not cover exact targets.");
        return new AuthorityModuleResult(Name,Schema,PlanHash,Columns,rows);
    }
    private static string[] Unknown(string key,string room,string reason)=>new[]{key,room,reason,"-","-","-","-","-","-","-","-","-"};
}