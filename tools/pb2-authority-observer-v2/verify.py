"""Strict structured observer envelope; exact IdentityInitialState verifier is unchanged and pinned."""
import argparse,datetime,hashlib,importlib.util,json,pathlib,re,uuid
READY=pathlib.Path(__file__).resolve().with_name('verify_ready_108.py')
READY_SHA='34a060a5920aac61b27d64986a8da03b00808f6d176630ace4b00c3ea0d9c4b8'
def need(ok,why):
    if not ok:raise ValueError(why)
def sha(raw):return hashlib.sha256(raw).hexdigest()
need(sha(READY.read_bytes())==READY_SHA,'unchanged independently scoped module verifier required');spec=importlib.util.spec_from_file_location('exact_ready_verify',READY);v=importlib.util.module_from_spec(spec);spec.loader.exec_module(v)
GLASS=pathlib.Path(__file__).resolve().with_name('verify_glass.py')
GLASS_SHA='8e79a883a876de8b67f8b5159d36f9606c49c44ace3d695c59dfe91c1d51a684'
need(sha(GLASS.read_bytes())==GLASS_SHA,'exact independently scoped Glass verifier required');gspec=importlib.util.spec_from_file_location('exact_glass_verify',GLASS);glassv=importlib.util.module_from_spec(gspec);gspec.loader.exec_module(glassv)
def pairs(items):
    d={}
    for k,x in items:need(k not in d,'duplicate JSON field');d[k]=x
    return d

def parse_json(raw):
    need(raw.endswith(b'\n') and b'\r' not in raw and len(raw)<8*1024*1024,'capture size/encoding')
    return json.loads(raw.decode('utf-8'),object_pairs_hook=pairs,parse_constant=lambda _:(_ for _ in ()).throw(ValueError('nonfinite JSON value')))
def exact_keys(o,names):need(type(o) is dict and set(o)==set(names),'exact structured field roster')
def int_bound(x,lo,hi):need(type(x) is int and lo<=x<=hi,'bounded integer shape');return x

def exact_module_rows(m,name,schema,plan_sha,columns,min_rows,max_rows):
    """Module has independent fixed schema/digest, not a dynamic plugin registry."""
    exact_keys(m,('name','schema','plan_sha256','row_count','rows_sha256','columns','rows'))
    need(type(columns) is list and len(columns)==len(set(columns)) and m['columns']==columns and m['name']==name and m['schema']==schema and m['plan_sha256']==plan_sha,'exact scoped module plan/schema')
    count=int_bound(m['row_count'],min_rows,max_rows);need(type(m['rows']) is list and len(m['rows'])==count,'exact row count')
    lines=[]
    for row in m['rows']:
        exact_keys(row,columns);need(tuple(row)==tuple(columns),'canonical column ordering')
        data=[row[k] for k in columns];need(all(type(x) is str and 0<len(x)<=1024 and '\t' not in x and '\r' not in x and '\n' not in x for x in data),'exact safe observation token shape')
        lines.append('\t'.join(data))
    canonical=('\n'.join(['\t'.join(columns),*lines])+'\n').encode('utf-8');need(sha(canonical)==m['rows_sha256'],'module canonical row digest differs')
    return lines,count

def verify(raw,plan,glass_plan,run,mvid,platform):
    j=parse_json(raw)
    exact_keys(j,('format','build_id','game_version','phase','run_guid','captured_utc_iso','observed_map_generation_sequence','phase_sequence','phase_receipt_id','observer_mvid','game_mvid','api_mvid','version_mvid','mirror_mvid','platform','registered_rooms','active_roots','excluded','complete_runtime','independent_pair_admission','authority','modules'))
    g,ver,mirror=v.MODULES[platform]
    need(j['format']=='pb2-authority-observer-v1' and type(j['build_id']) is int and j['build_id']==27538155 and j['game_version']==v.VERSION and j['phase']=='MapGenerated>WaitingForPlayers' and j['run_guid']==run and j['observer_mvid']==mvid and j['game_mvid']==g and j['api_mvid']==v.API and j['version_mvid']==ver and j['mirror_mvid']==mirror and j['platform']==platform,'exact build/barrier provenance')
    stamp=j['captured_utc_iso'];need(type(stamp) is str and re.fullmatch(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{7}Z',stamp) is not None,'UTC roundtrip capture time')
    datetime.datetime.fromisoformat(stamp[:-1]+'+00:00')
    need(type(j['observed_map_generation_sequence']) is int and j['observed_map_generation_sequence']==1 and type(j['phase_sequence']) is int and j['phase_sequence']==2 and j['phase_receipt_id']==run+'#map1#ready2','exact unique observer callback sequence')
    need(j['complete_runtime'] is False and j['independent_pair_admission'] is False and j['authority']=='HOLD','no authority promotion')
    rooms=int_bound(j['registered_rooms'],1,8192);roots=int_bound(j['active_roots'],0,rooms);excluded=int_bound(j['excluded'],0,rooms);need(roots+excluded==rooms,'complete room snapshot')
    need(type(j['modules']) is list and len(j['modules'])==2,'exact reviewed module composition')
    m=j['modules'][0];lines,count=exact_module_rows(m,'IdentityInitialState',v.SCHEMA,v.PLAN_SHA,v.HEADER.split('\t'),108,108*8192)
    header='\t'.join([v.SCHEMA,v.VERSION,'MapGenerated>WaitingForPlayers',run,mvid,g,v.API,ver,mirror,platform,v.PLAN_SHA]);module_raw=('\n'.join([header,v.HEADER,*lines,f'totals\t108\t{rooms}\t{count}\t{roots}\t{excluded}'])+'\n').encode('utf-8')
    # Reuse exact strict module verifier, including per-family/UNKNOWN/reference/index mismatch rules.
    parsed=v.verify(module_raw,plan,run,mvid,platform)
    gm=j['modules'][1];exact_module_rows(gm,glassv.NAME,glassv.SCHEMA,glassv.PLAN_SHA,glassv.COLUMNS,33,33);glass_parsed=glassv.verify_rows(gm,glass_plan,roots)
    identity_keys=set(v.parse_plan(plan));glass_keys={row['plan_component_key'] for row in glass_parsed['rows']}
    need(len(identity_keys)==108 and len(glass_keys)==33 and identity_keys.isdisjoint(glass_keys),'cross-module exact source key collision')
    need(sha(READY.read_bytes())==READY_SHA and sha(GLASS.read_bytes())==GLASS_SHA,'module verifier changed')
    return {'scope':'structured_pb2_authority_observer_ready_108_plus_glass33_partial','capture_shape':'PASS','capture_sha256':sha(raw),'build_id':27538155,'game_version':v.VERSION,'phase':j['phase'],'run_guid':run,'captured_utc_iso':stamp,'observed_map_generation_sequence':1,'phase_sequence':2,'phase_receipt_id':j['phase_receipt_id'],'observer_mvid':mvid,'platform':platform,'complete_runtime':False,'independent_pair_admission':False,'authority':'HOLD','modules':{'IdentityInitialState':dict(canonical_rows_sha256=m['rows_sha256'],module_verifier_sha256=READY_SHA,receipt=parsed),'GlassPublicState':dict(canonical_rows_sha256=gm['rows_sha256'],module_verifier_sha256=GLASS_SHA,receipt=glass_parsed)},'not_observed_modules':['World','Gameplay','Lifecycle','Physics','PedestalLockerDrawer']}

def main():
    p=argparse.ArgumentParser()
    for n in ('capture','plan','glass-plan','build-receipt'):p.add_argument('--'+n,required=True,type=pathlib.Path)
    p.add_argument('--build-receipt-sha',required=True);p.add_argument('--run',required=True);a=p.parse_args()
    braw=a.build_receipt.read_bytes();need(sha(braw)==a.build_receipt_sha.lower(),'compile receipt hash');b=json.loads(braw,object_pairs_hook=pairs)
    need(b['scope']=='compile-only' and b['version']==v.VERSION and b['steam_build']==27538155 and set(b['module_sha256'])=={'ReadyStateModule.cs','GlassReadyModule.cs'},'compile receipt scope')
    print(json.dumps(verify(a.capture.read_bytes(),a.plan.read_bytes(),a.glass_plan.read_bytes(),a.run,b['observer_mvid'],b['platform']),indent=2))
if __name__=='__main__':main()
