"""PB2 stock -07 vs source-level Rust room registration, not a server execution."""
import argparse, csv, hashlib, io, json, re
from collections import Counter
from pathlib import Path
PINS={'map':'9e3eb76017b6a8eceaf08c33faee5523618d06abf0305d309f36b7723b07a39c',
      'authored':'dcb6ef47c057fea18b8c59ae028c9172147110f81945313a252ce0f89d94f4c0',
      'world':'1d95411f320488eb107089cccbecf0ed2d0d2fa8da67b87e096294ceaed86994',
      'joins':'018bba2b340666702606e505c1ac9a41da00df9a4ea5b6b94ef6c603afea69a3',
      'log':'f12713791b341a7be0ab5f134dd4a0d0a1644eaeba6975614a44219eee769351'}
def check(ok,why):
    if not ok: raise ValueError(why)
def plan(data):
    rooms=data['rooms'];bases={};next_id=1
    for g in data['generators']:
        check(g['kind'] in ('lcz','atlas','ez','single'),'Unrecognised generator')
        for k in ([g['room']] if g['kind']=='single' else g['compatible_rooms']):
            k=next((v['room'] for v in rooms[k]['holiday_variants'] if v['holiday']==0),k)
            if k in bases:continue
            r=rooms[k];count=len(r['identities']);bl=min(max(r['max_amount'],1),12)
            bases[k]=(next_id,count,bl);next_id+=count*bl
            check(next_id<=2**32,'This input cannot be represented without ID wrapping')
    return bases
def report(inputs):
    pinned={}
    for k,path in inputs.items():
        b=path.read_bytes();check(hashlib.sha256(b).hexdigest()==PINS[k],'Wrong '+k+' revision');pinned[k]=b
    data=json.loads(pinned['map']);world=pinned['world'].decode().splitlines(); joins=json.loads(pinned['joins']); authored=json.loads(pinned['authored'])
    seeds=re.findall(rb'Server has successfully generated a random seed:\s*(-?\d+)',pinned['log'])
    check(len(seeds)==1,'Missing or ambiguous actual map seed')
    bases=plan(data);rows=[];families={};by_live_id={}
    for g in csv.DictReader((l for l in world[1:] if l.startswith(('kind\t','room\t','door\t','locker\t','generator\t'))),delimiter='\t'):
        if g['mirror_identity']=='present':
            by_live_id.setdefault(int(g['asset_id_u32']),[]).append(g)
    exact={r['windows_target_reference_key_not_linux_path_id']:r['same_run_same_entity_public_wrapper_rows'][0]
           for r in joins['rows'] if r['wrapper_join_status']=='exact' and len(r['same_run_same_entity_public_wrapper_rows'])==1}
    check(len(exact)==2,'Wrong exact hierarchy crosswalk')
    name_ids=Counter();strict=0
    for a in authored['rows']:
        key=a['source_key'];rk=a['room_source_key_from_sealed_ledger'];r=data['rooms'][rk]
        check(r['prefab']==a['root'] and rk in bases,'Room not registered')
        hits=[(i,x) for i,x in enumerate(r['identities']) if x['source_key']==key]
        check(len(hits)==1 and hits[0][1]['path']==a['path'],'Map-source path mismatch')
        i,x=hits[0];base,count,blocks=bases[rk]
        reservations=[base+i+count*j for j in range(blocks)]
        possible=[]
        for j,asset in enumerate(reservations):
            check(asset not in families,'Overlapping room reservations');families[asset]=key
            for live in by_live_id.get(asset,[]):
                if live['object_name']==x['object']:
                    name_ids[live['kind']]+=1
                    possible.append({'duplicate_block':j,'asset_id':asset,'kind':live['kind'],'same_object_name':live['object_name'],'net_id':int(live['net_id_u32'])})
        independent=None
        if key in exact:
            g=exact[key]
            check(int(g['asset_id']) in reservations and len(reservations)==1 and any(w['net_id']==g['net_id'] and w['kind']==g['kind'] for w in possible),'Registration differs from independently joined source path')
            strict+=1;independent={'asset_id':g['asset_id'],'net_id':g['net_id'],'unity_entity_id':g['unity_entity_id'],'kind':g['kind']}
        rows.append(dict(source_key=key,root=r['prefab'],path=a['path'],authored_asset_id=a['authored_asset_id'],
                         room_registration_base=base,room_identity_count=count,ordinal=i,reserved_effective_ids_by_possible_duplicate=reservations,
                         stock_same_id_and_name_candidates_not_path_witness=possible,independent_live_same_path_wrapper=independent))
    check(len(rows)==396 and strict==2,'Unexpected coverage')
    return {'status':'Source-level counter replay of the exact Rust registration algorithm; no native Rust test/stock launch in this operation.',
            'rust_source_blobs':{'generator.rs':'9ff92f10415b777a4713cc2d6e4c07b575881a64','map.rs':'d7976c3a3fc50cd613eba691db9024136a7769c1'},
            'inputs_sha256':PINS,'run':joins['run'],'actual_stock_seed':int(seeds[0]),'holiday_model':'None, observed target roots non-seasonal',
            'model_limit':'Reservations are not spawned instances. Matching effective ID plus object name in captured world is corroboration, not an independently witnessed hierarchy. The world capture has no source paths; only the separate Target8 same-entity joins qualify. No completeness or client parity claim.',
            'counts':{'eligible_authored':len(rows),'reserved_ids':len(families),'actual_same_path_wrappers':strict,'stock_same_id_name_matches_by_kind':dict(name_ids),
                      'authored_rows_with_same_id_name_at_least_once':sum(bool(x['stock_same_id_and_name_candidates_not_path_witness']) for x in rows)},'rows':rows}
if __name__=='__main__':
    p=argparse.ArgumentParser()
    for k in list(PINS)+['out']:p.add_argument(k,type=Path)
    a=p.parse_args();val=report({k:getattr(a,k) for k in PINS})
    with a.out.open('x',encoding='utf-8',newline='\n') as f:f.write(json.dumps(val,indent=2,sort_keys=True)+'\n')
