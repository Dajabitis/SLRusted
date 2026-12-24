"""Fixed ledger of already-admitted, non-seasonal nested ordinary room identities, PB2 Windows."""
import argparse
from collections import Counter
import importlib.util
import json
from pathlib import Path
spec=importlib.util.spec_from_file_location('envelope',Path(__file__).with_name('authored_mirror_five.py'))
e=importlib.util.module_from_spec(spec); spec.loader.exec_module(e)
LEDGER='753a7ff9e31fc55fe1ac6409e554105ce3476d6a02d42d453ece3ed0609ce585'
FIVE='0590611f4409f0d081d568e7ee3998147376fe9f10db06d365d150007d1ae468'
PLAN='e2ad4457b784881b55fd42580df73d4e9240e653fdb4ca7a410df8e5130c2080'
def selection(rows):
    chosen={}
    for r in rows:
        key=r['source_key']
        e.guard(key not in chosen and r['path'].startswith(r['root']+'/'),'Duplicate or invalid ledger path')
        if not r['root'].endswith((' Christmas',' Halloween')):
            prefix,number=key.split(':')
            e.guard(prefix==e.ROOM and int(number)>0 and str(int(number))==number,'Wrong local source key')
            chosen[key]=r
    return chosen

def ancestry(source,go,go_id):
    visited=set();names=[]
    while True:
        e.guard(go_id not in visited and len(visited)<256,'Cycle or invalid host ancestry')
        visited.add(go_id); names.append(go.m_Name)
        # Inspect native class tags on *this* object's declared components only. No script bodies.
        t_ids=[p.component.m_PathID for p in go.m_Component if p.component.m_FileID==0 and source.objects[p.component.m_PathID].type.name=='Transform']
        e.guard(len(t_ids)==1,'Transform missing/ambiguous')
        t=source.objects[t_ids[0]].read()
        e.guard(t.m_GameObject.m_FileID==0 and t.m_GameObject.m_PathID==go_id and t.m_Father.m_FileID==0,'Wrong transform owner')
        if t.m_Father.m_PathID==0:break
        parent=source.objects[t.m_Father.m_PathID];e.guard(parent.type.name=='Transform','Parent is not a Transform')
        pt=parent.read();e.guard(pt.m_GameObject.m_FileID==0,'Non-local parent owner')
        go_id=pt.m_GameObject.m_PathID; obj=source.objects[go_id];e.guard(obj.type.name=='GameObject','Parent owner is not a GameObject')
        go=obj.read()
    return '/'.join(reversed(names))

def export(reference,ledger,existing):
    raw=json.loads(e.pinned(ledger,LEDGER)); saved=json.loads(e.pinned(existing,FIVE))
    e.guard(raw['complete_runtime'] is False and saved['complete_runtime'] is False,'Unexpected input scope')
    all_rows=raw['rows'];e.guard(len(all_rows)==len({r['source_key'] for r in all_rows})==828,'Wrong ledger population')
    picked=selection(all_rows); keys=sorted(picked)
    e.guard(len(keys)==396 and e.sha(('\n'.join(keys)+'\n').encode())==PLAN,'Wrong approved nonseasonal key set')
    cache={r['source_key']:r for r in saved['rows']};e.guard(set(cache)=={f'{e.ROOM}:{k}' for k in e.KEYS}<=set(keys),'Unexpected cached subset')
    source,scripts,version,node,pins=e._open(reference);e.guard(pins==saved['inputs_sha256'],'Source differs from accepted five')
    rows=[]; covered=Counter()
    for key in keys:
        expected=picked[key]
        if key in cache:
            row=cache[key];e.guard(row['root']==expected['root'] and row['path']==expected['path'],'Cached row violates ledger ownership')
            provenance='previous_exact_five'
        else:
            native,new=e._read(source,scripts,node,int(key.split(':')[1]))
            path=ancestry(source,native,int(new['game_object_key'].split(':')[1]))
            e.guard(path==expected['path'],'Native rooted hierarchy does not match ledger at '+key)
            row={**new,'root':expected['root'],'path':path}
            provenance='new_targeted_read'
        covered[expected['category']]+=1
        rows.append({**row,'room_source_key_from_sealed_ledger':expected['room_key'],'evidence':provenance})
    by_asset=Counter(r['authored_asset_id'] for r in rows)
    return dict(format='pb2-ordinary-authored-mirror-room-ledger-v1',steam_build=27538155,unity_version=version,
        complete_runtime=False,complete_templates=False,scope='Only Windows authored Mirror.NetworkIdentity envelopes within the sealed room cohort; no initialized runtime IDs, broad scene/prefab discovery, serialized gameplay defaults or seasonal variants.',
        sha256_inputs=pins,sha256_ledger=LEDGER,sha256_key_plan=PLAN,sha256_previous_five=FIVE,
        coverage=dict(ledger_total=len(all_rows),eligible=len(keys),seasonal_roots_excluded=len(all_rows)-len(keys),missing=0,from_prior=len(cache),new=len(keys)-len(cache),room_roots=len({r['root'] for r in rows}),by_ledger_category=dict(covered),
                      distinct_authored_asset_ids=len(by_asset),nonunique_authored_asset_ids=sum(v>1 for v in by_asset.values()),zero_authored_asset_id_rows=by_asset[0],nonzero_authored_scene_id_rows=sum(r['authored_scene_id_hex']!='0000000000000000' for r in rows)),rows=rows)
if __name__=='__main__':
    p=argparse.ArgumentParser()
    for name in ('reference','ledger','previous','output'):p.add_argument(name,type=Path)
    a=p.parse_args();value=export(a.reference,a.ledger,a.previous)
    with a.output.open('x',encoding='utf-8',newline='\n') as f:f.write(json.dumps(value,indent=2,sort_keys=True)+'\n')
