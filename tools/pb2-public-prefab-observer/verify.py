"""Verify an exact private Linux NetworkManager-declared prefab list capture, not a wire schema."""
import argparse
from collections import Counter, defaultdict
from pathlib import Path
import hashlib
import json
import re
import uuid

DLL = "cb633e505709784f6482281bd5af3b777587cef4ab398b474d0fa50bcec85832"
MVID = "caeafb69-a396-4cb1-b02b-1ae995d9fba8"
VERSION = "15.0.0-public-beta-2-78f82a89"
MODULES = ("220bfbd5-0aa5-4073-a9d1-93711487ac78","6581733d-ea82-4e93-a4d3-9b7e9255341c","f0e0f183-baa8-480c-a9a8-beef054553d5","ecd95327-1a6d-4731-b171-c569015c6318")
COLUMNS = "manager_list_ordinal\tstatus\tprefab_name\tasset_id_u32\tpublic_array\tfamily\tobserved_array_index"
OMIT = {"null_or_destroyed","configured_player_omitted","scene_object_omitted","player_root_omitted","no_reviewed_ordinary_family","ordinary_root_without_identity"}
FAMILIES = {"door","locker","generator","item_pickup","admin_toy"}
def check(ok, error):
    if not ok: raise ValueError(error)
def sha(raw):return hashlib.sha256(raw).hexdigest()
def natural(s,bound):
    check(re.fullmatch(r"0|[1-9][0-9]{0,9}",s) and int(s)<=bound,"Invalid integer")
    return int(s)
def parse(raw,run):
    u=uuid.UUID(run);check(str(u)==run and u.int and 0<len(raw)<=32*1024*1024 and raw.endswith(b"\n") and b"\r" not in raw and b"\0" not in raw,"Invalid capture framing/run")
    lines=raw.decode().split("\n")[:-1]
    check(3<=len(lines) and lines[:2]==["\t".join(("pb2-manager-prefabs-v1",VERSION,"MapGenerated>WaitingForPlayers",run,MVID,*MODULES,"linux")),COLUMNS],"Wrong plugin/phase")
    footer=lines[-1].split("\t");check(len(footer)==4 and footer[0]=="totals","Missing totals")
    total,known,unclassified=(natural(x,10000) for x in footer[1:]); per={}; indexed=set(); families=Counter(); slots=Counter()
    for line in lines[2:-1]:
        fields=line.split("\t");check(len(fields)==7,"Invalid row width")
        idx,why,name,asset,arr,family,pos=fields;idx=natural(idx,9999);check(idx<total,"Ordinal outside source list")
        if why=="ordinary":
            check(0<len(name)<=1024 and arr in {"available","not_initialized"} and family in FAMILIES,"Unknown/invalid ordinary descriptor")
            aid=natural(asset,2**32-1);sig=(why,name,aid,arr)
            check(idx not in per or sig==per[idx],"Same ordinal described conflicting prefabs")
            if pos!="-":
                pi=natural(pos,2**31-1);check(arr=="available" and (idx,pi) not in indexed,"Slot reused/not available")
                indexed.add((idx,pi));slots["located"]+=1
            else:slots["not_observed"]+=1
            families[family]+=1;per[idx]=sig
        else:
            check(idx not in per and why in OMIT and all(v=="-" for v in fields[2:]),"Omitted slot cannot provide identity or repeat")
            per[idx]=(why,)
    counts=Counter(v[0] for v in per.values()); check(set(per)==set(range(total)) and counts["ordinary"]==known and counts["no_reviewed_ordinary_family"]==unclassified,"Incomplete or conflicting list totals")
    groups=defaultdict(list)
    for n,entry in per.items():
        if entry[0]=="ordinary":groups[entry[2]].append(n)
    return {"scope":"The manager's configured list only; unknown, live and player roots not enumerated; no generated runtime-schema values.",
            "configured_list_entries":total,"reviewed_ordinary_entries":known,"empty_manager_list":total==0,
            "slot_status_counts":dict(sorted(counts.items())),"known_family_component_occurrences":dict(sorted(families.items())),
            "known_public_array_slot_receipts":dict(sorted(slots.items())),"distinct_nonzero_ordinary_asset_ids":sum(k!=0 for k in groups),
            "zero_asset_id_entries":len(groups.get(0,[])),"shared_nonzero_asset_ids":{str(k):v for k,v in groups.items() if k and len(v)>1},"complete_runtime":False}
def marker(log,run):
    key=("PB2 public manager prefab capture complete: "+run).encode();lines=[s for s in log.splitlines() if key in s]
    check(len(lines)==1 and lines[0].count(key)==1 and (lines[0]==key or lines[0].endswith((b" "+key,b"\t"+key))),"Missing or malformed log marker")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for x in ("capture","plugin","build-receipt","server-log","out"):p.add_argument("--"+x,type=Path,required=True)
    p.add_argument("--run-id",required=True);a=p.parse_args()
    try:
        check(a.capture.name=="manager-prefabs-"+a.run_id+".tsv" and a.capture.stat().st_size<=32*1024*1024,"Wrong capture")
        br=a.build_receipt.read_bytes();build=json.loads(br)
        check(build["scope"]=="compile-only" and build["platform"]=="linux" and build["steam_build"]==27538155 and build["version"]==VERSION and build["observer_mvid"]==MVID and sha(a.plugin.read_bytes())==build["observer_sha256"].lower()==DLL,"Unknown build or binary")
        raw=a.capture.read_bytes();log=a.server_log.read_bytes();out=parse(raw,a.run_id);marker(log,a.run_id)
        out.update(run=a.run_id,build=27538155,observer_sha256=DLL,build_receipt_sha256=sha(br),server_log_sha256=sha(log),capture_sha256=sha(raw))
        with a.out.open("x",encoding="utf-8",newline="\n") as f:json.dump(out,f,indent=2,allow_nan=False);f.write("\n")
    except (OSError,ValueError,TypeError,KeyError) as e:p.exit(2,"Not admitted: "+str(e)+"\n")
if __name__=="__main__":main()
