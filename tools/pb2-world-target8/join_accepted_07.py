"""Generate a private, revision-pinned World/Target8 crosswalk for the accepted -07 capture only."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path

PINS = {
    "world":"1d95411f320488eb107089cccbecf0ed2d0d2fa8da67b87e096294ceaed86994",
    "targets":"976ac15e5dd773c94cfc4b7b65e0dc641967dc8f013b1b51bff5260b7e7b73d5",
    "world_admission":"9f5b9a53cbe4e3650563dedd bf454af47f0b9d39430a4d0b475708085a4acacf".replace(" ",""),
    "target_admission":"b240ae0e96bcf7b82eb12bdd9ac07135cff5e6a4aebd192ccbdae0b8c242e4a2",
    "plan":"d3bc9a0b1a0c0bbe1e60afc88d965f91f1d15b6bc0ad9dead3055a37fd957e3b",
    "authored":"ce18406749d84ac072a3cad70aa76e4b06a579b368b5e00ef9bc283c4da84572",
}
RUN="3d6b6008-6130-41dd-ad0b-81e73d1c67a9"
def pin(raw):
    return hashlib.sha256(raw).hexdigest()
def require(test,reason):
    if not test:raise ValueError(reason)
def data_rows(raw):
    lines=raw.decode().splitlines();header=lines[1].split("\t")
    for line in lines[2:]:
        parts=line.split("\t")
        if parts[0] in {"totals","excluded"}:break
        require(len(parts)==len(header),"record width")
        yield dict(zip(header,parts))
def build(parts):
    require(set(parts)==set(PINS) and all(pin(v)==PINS[k] for k,v in parts.items()),"Expected exact admitted stock inputs")
    wa,ta=(json.loads(parts[k]) for k in ("world_admission","target_admission"))
    require(wa["run"]==ta["run"]==RUN and wa["capture_sha256"]==PINS["world"] and ta["capture_sha256"]==PINS["targets"] and wa["server_log_sha256"]==ta["server_log_sha256"],"Admissions do not describe the same run")
    common={"steam_build":27538155,"revision":"4bb59b7388944f325129fedeb968e313b1da6aa2","platform":"linux",
            "run":RUN,"phase":"MapGenerated>WaitingForPlayers","server_log_sha256":wa["server_log_sha256"],"inputs":PINS,
            "complete_runtime":False,"raw_world_observer_sha256":wa["observer_sha256"],"target_observer_sha256":ta["observer_sha256"]}
    author={r["source_key"]:r for r in json.loads(parts["authored"])["rows"]}
    plan={k:(rt,rel) for k,rt,rel in (s.split("\t") for s in parts["plan"].decode().splitlines())}
    by_entity=defaultdict(list); by_asset=defaultdict(list); by_state=Counter(); by_kind=Counter()
    by_net=defaultdict(set); scene0=net0=0
    for row in data_rows(parts["world"]):
        kind=row["kind"];by_kind[kind]+=1
        ent=row["unity_entity_id"]; state=row["mirror_identity"]; by_state[state]+=1
        a,sc,n=(None,None,None) if state!="present" else tuple(int(row[x]) for x in ("asset_id_u32","scene_id_u64","net_id_u32"))
        entry={"kind":kind,"label":row["type"],"object_name":row["object_name"],"unity_entity_id":ent,"identity_state":state,"asset_id":a,"scene_id":sc,"net_id":n}
        by_entity[ent].append(entry)
        if a is not None:by_asset[a].append(entry)
        if n is not None:
            if n: by_net[n].add(ent)
            else: net0+=1
        if sc==0:scene0+=1
    require(dict(by_kind)==wa["counts"]["loaded"] and sum(by_kind.values())==407,"Loaded registry totals disagree")
    target=[]
    for row in data_rows(parts["targets"]):
        k=row["target_reference_key"]; rt,rel=plan[k];a=author[k]
        require(a["prefab"]==rt and a["path"]==rt+"/"+rel,"Authored scope mismatch")
        present=row["outcome"]=="present";ent=row["target_entity_id"] if present else None
        families={name:int(row[name]) for name in ("box_colliders","door_variants","emergency_generators","network_identities","blast_doors","basic_doors","pryable_doors")} if present else None
        matches=by_entity.get(ent,[]) if present else []
        target.append({"windows_target_reference_key_not_linux_path_id":k,"authored_room":rt,"authored_relative_path":rel,
                       "outcome":row["outcome"],"runtime_room_entity_id":row["room_entity_id"] if present else None,"runtime_target_entity_id":ent,
                       "active_in_hierarchy":row["active_in_hierarchy"]=="1" if present else None,
                       "direct_public_family_counts_nonadditive":families,"same_run_same_entity_public_wrapper_rows":matches,
                       "wrapper_join_status":"exact" if matches else ("no_match_in_four_registries" if present else "not_observed_in_this_layout"),
                       "unclassified_authored_direct_script_count_before_this_run":a["unreviewed_mono_count"],
                       "unknown_script_type_names":"not determined by this observation"})
    require(len(target)==8 and sum(r["outcome"]=="present" for r in target)==5,"Unexpected target coverage")
    groups=[]
    for aid,items in sorted(by_asset.items()):
        kt=Counter(r["kind"] for r in items);labels=Counter(r["label"] for r in items)
        groups.append({"asset_id":aid,"rows":len(items),"kind_counts":dict(sorted(kt.items())),"public_label_counts":dict(sorted(labels.items())),
                       "distinct_unity_entities":len({r["unity_entity_id"] for r in items}),"distinct_nonzero_net_ids":len({r["net_id"] for r in items if r["net_id"]}),
                       "cross_kind":len(kt)>1,"multiple_public_labels":len(labels)>1})
    regs=common|{"scope":"Observed public room/door/locker/generator registry only; a repeated AssetId can be shared by instances. Labels are not authoritative prefab IDs.",
           "loaded_rows":sum(by_kind.values()),"loaded_by_kind":dict(sorted(by_kind.items())),"identity_state_counts":dict(sorted(by_state.items())),
           "distinct_observed_asset_ids_including_zero":len(groups),"zero_asset_id_rows":len(by_asset.get(0,[])),
           "zero_scene_id_rows":scene0,"zero_net_id_rows":net0,"multiple_distinct_entities_by_same_nonzero_net_id":{str(n):sorted(e) for n,e in by_net.items() if len(e)>1},
           "cross_kind_asset_ids":[g["asset_id"] for g in groups if g["cross_kind"]],"shared_asset_ids_across_multiple_rows":sum(g["rows"]>1 for g in groups),"asset_groups":groups}
    return common|{"scope":"Exact public Unity entity join in one runtime sample only; not an original Linux asset source-key mapping or gameplay proof.","matched_hierarchies":5,"target_count":8,"rows":target},regs
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in PINS:p.add_argument("--"+key.replace("_","-"),type=Path,required=True)
    p.add_argument("--new-output-dir",type=Path,required=True);a=p.parse_args()
    pair=build({k:getattr(a,k).read_bytes() for k in PINS});a.new_output_dir.mkdir(exist_ok=False)
    for name,obj in zip(("target8-same-run-joins-v2.json","world407-public-asset-groups.json"),pair):
        with (a.new_output_dir/name).open("x",encoding="utf-8",newline="\n") as f:json.dump(obj,f,indent=2,sort_keys=True,allow_nan=False);f.write("\n")
