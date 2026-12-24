"""Admit a single provenance-bound public exact-path observation (Linux profile only)."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import uuid

PLAN = "d3bc9a0b1a0c0bbe1e60afc88d965f91f1d15b6bc0ad9dead3055a37fd957e3b"
VERSION = "15.0.0-public-beta-2-78f82a89"
LINUX_DLL = "f49a885e408d977497cd22be145142cf1571b7d0c63ab1c9e3caabae8278e88c"
LINUX_MVID = "70689a5b-1e48-4197-aaca-bb9989daa01d"
MODULES = ("220bfbd5-0aa5-4073-a9d1-93711487ac78","6581733d-ea82-4e93-a4d3-9b7e9255341c","f0e0f183-baa8-480c-a9a8-beef054553d5","ecd95327-1a6d-4731-b171-c569015c6318")
READY_DLL = "d01df4551a3283cf08bb9810923f64f496e411d9cb10d4bd2d24fa697803d3e0"
READY_MVID = "f8585c4e-d16b-408a-89e8-712466948818"
COLUMNS = "target_reference_key\troom_entity_id\toutcome\ttarget_entity_id\tactive_in_hierarchy\tbox_colliders\tdoor_variants\temergency_generators\tnetwork_identities\tblast_doors\tbasic_doors\tpryable_doors"
OUTCOMES = {"present","no_matching_registered_room","ambiguous_segment","missing_segment","sibling_limit"}
def require(check, error):
    if not check: raise ValueError(error)
def sha(raw): return hashlib.sha256(raw).hexdigest()
def natural(s):
    require(re.fullmatch(r"0|[1-9][0-9]{0,8}",s), "Not a canonical count")
    return int(s)
def parse(raw, plan, run):
    require(sha(plan) == PLAN, "Unknown private path plan")
    expected = {line.split("\t")[0] for line in plan.decode().splitlines()}
    return parse_rows(raw, expected, run)
def parse_rows(raw, expected, run):
    u=uuid.UUID(run);require(str(u)==run and u.int and len(expected)==8, "Unexpected run or source set")
    require(0 < len(raw) <= 16*1024*1024 and raw.endswith(b"\n") and b"\r" not in raw and b"\0" not in raw,"Invalid capture framing")
    lines=raw.decode().split("\n")[:-1]
    ready=lines[0].startswith("pb2-ready-target8-v1\t")
    fmt,phase,module=("pb2-ready-target8-v1","MapGenerated>WaitingForPlayers",READY_MVID) if ready else ("pb2-public-target8-v1","MapGenerated",LINUX_MVID)
    require(len(lines)>=11 and lines[:2]==["\t".join((fmt,VERSION,phase,run,module,*MODULES,"linux",PLAN)),COLUMNS],"Wrong target, profile, modules or header")
    footer=lines[-1].split("\t");require(len(footer)==(8 if ready else 4) and footer[:2]==["totals","8"],"Missing totals")
    room_count=natural(footer[2]);require(0<room_count<=8192 and natural(footer[3])==len(lines)-3,"Bad registry or row count")
    loaded=room_count; exclusions=[0,0,0]
    if ready:
        loaded,*exclusions=map(natural,footer[4:])
        require(loaded+sum(exclusions)==room_count, "Room registry partition is incomplete")
    missing=("no_match_in_loaded_subset" if sum(exclusions) else "no_matching_loaded_registered_room") if ready else "no_matching_registered_room"
    allowed=(OUTCOMES-{"no_matching_registered_room"})|{missing}
    roots={key:set() for key in expected}; outcomes=Counter(); found=set()
    for line in lines[2:-1]:
        fields=line.split("\t");require(len(fields)==12,"Bad sample row")
        key,room,status,target,active,*counts=fields
        require(key in expected and status in allowed and 0<len(room)<=1024 and room not in roots[key],"Unknown/duplicate target")
        roots[key].add(room); outcomes[status]+=1
        if status=="present":
            require(room!="-" and target!="-" and 0<len(target)<=1024 and active in ("0","1"),"Invalid matched object")
            list(map(natural,counts));found.add(key)
        else:
            require((room=="-")==(status==missing) and all(v=="-" for v in [target,active,*counts]),"Nonmatched row cannot assert observation")
    require(all(v and len(v-{"-"})<=loaded and ("-" not in v or v=={"-"}) for v in roots.values()),"Missing/mixed target scope")
    return {"targeted_source_keys":8,"sources_with_at_least_one_exact_path_match":len(found),"registered_rooms":room_count,
            "phase":phase,"loaded_rooms":loaded,"excluded_rooms":dict(zip(("null_or_destroyed","invalid_scene","valid_scene_not_loaded"),exclusions)),"row_counts_by_outcome":dict(outcomes),"complete_runtime":False}
def marker(log,run,ready=False):
    exact=(("PB2 ready world targets complete: " if ready else "PB2 exact world targets complete: ")+run).encode("ascii")
    lines=[x for x in log.splitlines() if exact in x]
    require(len(lines)==1 and (lines[0]==exact or lines[0].endswith((b" "+exact,b"\t"+exact))) and lines[0].count(exact)==1, "Missing, malformed or duplicate completion marker")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for x in ("plan","capture","observer","build-receipt","server-log","out"):p.add_argument("--"+x,type=Path,required=True)
    p.add_argument("--run-id",required=True);a=p.parse_args()
    try:
        require(a.capture.name in {p+a.run_id+".tsv" for p in ("observed-target8-","ready-target8-")} and a.capture.stat().st_size<=16*1024*1024 and a.plan.stat().st_size==722,"Bad capture or plan")
        build=a.build_receipt.read_bytes(); b=json.loads(build); dll=sha(a.observer.read_bytes())
        require(b["scope"]=="compile-only" and b["platform"]=="linux" and b["version"]==VERSION and b["steam_build"]==27538155 and (b["observer_mvid"],dll) in {(LINUX_MVID,LINUX_DLL),(READY_MVID,READY_DLL)} and dll==b["observer_sha256"].lower(),"Wrong build receipt or DLL")
        raw=a.capture.read_bytes();log=a.server_log.read_bytes();marker(log,a.run_id,dll==READY_DLL)
        require(raw.split(b"\n",1)[0].split(b"\t")[4:5]==[b["observer_mvid"].encode()] and a.capture.name.startswith("ready-target8-")== (dll==READY_DLL),"Mismatched observer capture")
        result=parse(raw,a.plan.read_bytes(),a.run_id)
        result.update(build=27538155,profile="linux",run=a.run_id,plan_sha256=PLAN,capture_sha256=sha(raw),observer_sha256=dll,server_log_sha256=sha(log),build_receipt_sha256=sha(build))
        with a.out.open("x",encoding="utf-8",newline="\n") as f:json.dump(result,f,indent=2);f.write("\n")
    except (OSError,ValueError,TypeError,KeyError) as e:p.exit(2,"Not admitted: "+str(e)+"\n")
if __name__=="__main__":main()
