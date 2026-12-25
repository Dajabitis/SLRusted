"""Validate bounded observation shape; a valid receipt is NOT target authority."""
import argparse
import collections
import hashlib
import json
from pathlib import Path
import uuid

PLAN_SHA = "230df8b509d4cf6bf1e73b524e8a23b352718f2e180a46972b1e24eb072d24c4"
VERSION = "15.0.0-public-beta-2-78f82a89"
MODULES = {
    "linux": ("220bfbd5-0aa5-4073-a9d1-93711487ac78", "f0e0f183-baa8-480c-a9a8-beef054553d5", "ecd95327-1a6d-4731-b171-c569015c6318"),
    "windows": ("089a01e2-f047-4e00-bc30-fadd70a8a3f2", "92f0a68b-79b9-47b6-abec-f48465ad9158", "71b5209e-d55b-4da0-b6ef-fab89fbdf824"),
}
API = "6581733d-ea82-4e93-a4d3-9b7e9255341c"
PATHS = ("present","missing_segment","ambiguous_segment","sibling_limit")
UNKNOWN = {"UNKNOWN_authored_collision", "UNKNOWN_no_matching_loaded_registered_room", "UNKNOWN_inactive_target",
           "UNKNOWN_nonunique_known_reference", "UNKNOWN_owner_array_unavailable", "UNKNOWN_repeated_reference"}
UNKNOWN.update("UNKNOWN_path_"+a+"_"+b for a in PATHS for b in PATHS if (a,b)!=("present","present"))

def must(ok, why):
    if not ok:
        raise ValueError(why)
def number(s, low, high):
    n = int(s)
    must(str(n)==s and low<=n<=high, "invalid count/ordinal")
    return n

FAMILIES=collections.Counter({'breakable':18,'elevator':5,'checkpoint':7,'wallable':6,'emergency':1,'breakable_single':71})
DUAL={'breakable','elevator'}
NA='NOT_APPLICABLE'
HEADER='plan_component_key\tloaded_room_ordinal\toutcome\towner_a_array_index\towner_b_array_index\teffective_owner_ref\teffective_owner_array_membership\tcomponent_index_u8\tindex_comparison\tstate_status\ttarget_state_bool\tactive_locks_u16\tdoor_id_u8\tbreakable_is_destroyed_public\tcheckpoint_sequence_public_enum_number\twallable_bitmask_public_byte\temergency_engaged_public_bool'
SCHEMA='pb2-ready-ordinary-combined-state-v2'
STATE_FIELDS=('target_state','active_locks','door_id','breakable_is_destroyed_public','checkpoint_sequence_public_enum_number','wallable_bitmask_public_byte','emergency_engaged_public_bool')
UNKNOWN.update('UNKNOWN_path_'+a+'_NOT_APPLICABLE' for a in PATHS if a!='present')

def parse_plan(plan):
    must(hashlib.sha256(plan).hexdigest()==PLAN_SHA,'wrong exact combined plan')
    rows=[line.split('\t') for line in plan.decode('utf-8').splitlines()]
    must(len(rows)==108 and all(len(r)==8 for r in rows) and len({r[0] for r in rows})==108,'target roster')
    must(collections.Counter(r[1] for r in rows)==FAMILIES,'family counts')
    for r in rows:
        must(r[7] in ('unique','ambiguous'),'target eligibility')
        if r[1] not in DUAL:must(r[5:]==['-','-','unique'],'single owner target')
    return {r[0]:(r[1],r[7]) for r in rows}

def boolean(token):
    must(token in ('0','1'),'invalid public Boolean')
    return token=='1'

def verify_state(fields,family):
    active={'breakable':{0,1,2,3},'breakable_single':{0,1,2,3},'elevator':{0,1,2},'checkpoint':{4},'wallable':{5},'emergency':{6}}[family]
    parsers=(boolean,lambda x:number(x,0,65535),lambda x:number(x,0,255),boolean,lambda x:number(x,-2**63,2**63-1),lambda x:number(x,0,255),boolean)
    state={}
    for i,(name,raw) in enumerate(zip(STATE_FIELDS,fields)):
        if i in active:state[name]=parsers[i](raw)
        else:must(raw==NA,'nonapplicable family field cannot contain data');state[name]=NA
    return state

def verify(raw,plan,run,observer_mvid,platform):
    targets=parse_plan(plan)
    must(str(uuid.UUID(run))==run and uuid.UUID(run).int!=0,'run GUID')
    must(str(uuid.UUID(observer_mvid))==observer_mvid and uuid.UUID(observer_mvid).int!=0,'observer GUID')
    game,ver,mirror=MODULES[platform]
    must(raw.endswith(b'\n') and b'\r' not in raw and len(raw)<8*1024*1024,'capture encoding/limit')
    lines=raw.decode('utf-8').splitlines()
    must(lines[0].split('\t')==[SCHEMA,VERSION,'MapGenerated>WaitingForPlayers',run,observer_mvid,game,API,ver,mirror,platform,PLAN_SHA],'capture source/barrier')
    must(lines[1]==HEADER,'capture schema')
    foot=lines[-1].split('\t');must(len(foot)==6 and foot[:2]==['totals','108'],'footer')
    rooms=number(foot[2],1,8192);count=number(foot[3],108,108*8192);roots=number(foot[4],0,rooms);excluded=number(foot[5],0,rooms)
    must(roots+excluded==rooms and count==len(lines)-3,'complete row roster')
    grouped=collections.defaultdict(list);unique=set();must(lines[2:-1]==sorted(lines[2:-1]),'row order')
    for line in lines[2:-1]:
        f=line.split('\t');must(len(f)==17,'row shape')
        key,ordinal,outcome,a,b,owner,member,index,comparison,state_status,*values=f
        must(key in targets and (key,ordinal) not in unique,'unexpected/repeated target instance');unique.add((key,ordinal));family,eligibility=targets[key];dual=family in DUAL
        row={'room_ordinal':None,'outcome':outcome,'owner_a_array_index':None,'owner_b_array_index':None,'effective_owner':None,'effective_owner_array_membership':None,'component_index':None,'index_comparison':None,'public_state_status':None,'public_state':None}
        if outcome=='observed_reference':
            must(eligibility=='unique' and ordinal!='-','must identify known loaded target');row['room_ordinal']=number(ordinal,0,roots-1)
            ai=number(a,-1,1023)
            if dual:bi=number(b,-1,1023)
            else:must(b==NA,'single owner B is not applicable');bi=None
            valid=('parent','child') if dual else ('single',)
            must(owner in (*valid,'UNKNOWN_absent','UNKNOWN_other_not_read'),'effective owner reference')
            effective=ai if owner in ('parent','single') else bi if owner=='child' else None
            expected_member='UNKNOWN' if effective is None else 'present' if effective>=0 else 'absent'
            must(member==expected_member,'effective owner reference/array membership mismatch')
            row.update(owner_a_array_index=ai,owner_b_array_index=bi if dual else NA,effective_owner=owner,effective_owner_array_membership=member)
            if member=='present':
                ci=number(index,0,255);expected_comp='matches_ordinal' if ci==effective else 'mismatch_ordinal_HOLD'
                must(comparison==expected_comp,'ComponentIndex is actual public byte, comparison must use independent effective-owner array ordinal')
                if expected_comp=='matches_ordinal':must(state_status=='observed_public_state','bound matching index requires public state');state=verify_state(values,family)
                else:must(state_status=='UNKNOWN_component_index_mismatch' and all(v=='-' for v in values),'mismatch must preserve index but no state values');state=None
                row.update(component_index=ci,index_comparison=comparison,public_state_status=state_status,public_state=state)
            else:
                must(index=='-' and comparison==state_status=='UNKNOWN_unbound_effective_owner' and all(v=='-' for v in values),'unbound owner cannot have index/state values')
                row.update(index_comparison=comparison,public_state_status=state_status)
        else:
            must(outcome in UNKNOWN and all(x=='-' for x in f[3:]),'unknown cannot have owner/index/state evidence')
            must((eligibility=='ambiguous')==(outcome=='UNKNOWN_authored_collision'),'authored collision not queried')
            if outcome in ('UNKNOWN_authored_collision','UNKNOWN_no_matching_loaded_registered_room'):must(ordinal=='-','unmatched cannot have ordinal')
            else:row['room_ordinal']=number(ordinal,0,roots-1)
            if outcome.startswith('UNKNOWN_path_'):
                must(outcome.endswith('_NOT_APPLICABLE')!=dual,'path reason must distinguish single/dual owner')
        grouped[key].append(row)
    must(set(grouped)==set(targets),'missing target')
    summary={};family_totals={f:collections.Counter(planned=FAMILIES[f]) for f in FAMILIES}
    for key,rows in grouped.items():
        must((key,'-') not in unique or len(rows)==1,'unmatched plus observed instances')
        family,eligibility=targets[key];s=collections.Counter(x['outcome'] for x in rows);c=family_totals[family]
        observed=[x for x in rows if x['outcome']=='observed_reference'];c['observed_groups']+=bool(observed);c['observed_rows']+=len(observed)
        c['bound_rows']+=sum(x['effective_owner_array_membership']=='present' for x in rows);c['index_matches']+=sum(x['index_comparison']=='matches_ordinal' for x in rows);c['index_mismatches']+=sum(x['index_comparison']=='mismatch_ordinal_HOLD' for x in rows);c['state_rows']+=sum(x['public_state'] is not None for x in rows);c['unknown_groups']+=not observed
        summary[key]={'family':family,'statuses':dict(s),'observations':rows}
    return {'scope':'partial-local-public-combined-ready-state-only','complete_runtime':False,'independent_pair_admission':False,'capture_shape':'PASS',
            'capture_sha256':hashlib.sha256(raw).hexdigest(),'plan_sha256':PLAN_SHA,'platform':platform,'registered_rooms':rooms,'loaded_active_rooms':roots,'excluded':excluded,
            'family_totals':{f:dict(v) for f,v in family_totals.items()},'index_observation_status':'HOLD_mismatch_observed' if any(v['index_mismatches'] for v in family_totals.values()) else 'observed_matches_only_not_full_order_proof' if any(v['index_matches'] for v in family_totals.values()) else 'NOT_OBSERVED',
            'targets':summary,'authority':'HOLD','literal_wire_semantics':'UNPROVED'}

def main():
    p=argparse.ArgumentParser()
    for name in ('capture','plan','build-receipt'):p.add_argument('--'+name,required=True,type=Path)
    p.add_argument('--build-receipt-sha',required=True);p.add_argument('--run',required=True);o=p.parse_args()
    receipt=o.build_receipt.read_bytes();must(hashlib.sha256(receipt).hexdigest()==o.build_receipt_sha.lower(),'compile receipt hash');b=json.loads(receipt)
    must(b['scope']=='compile-only' and b['version']==VERSION and b['steam_build']==27538155,'compile receipt scope')
    print(json.dumps(verify(o.capture.read_bytes(),o.plan.read_bytes(),o.run,b['observer_mvid'],b['platform']),indent=2))
if __name__=='__main__':main()
