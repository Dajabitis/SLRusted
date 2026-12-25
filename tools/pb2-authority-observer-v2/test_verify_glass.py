"""Synthetic verifier controls only. Never interpreted as stock observation."""
import runpy, pathlib, copy, hashlib
r=pathlib.Path(__file__).resolve().parent; p=r/'verify_glass.py'; assert hashlib.sha256(p.read_bytes()).hexdigest()=='8e79a883a876de8b67f8b5159d36f9606c49c44ace3d695c59dfe91c1d51a684'; m=runpy.run_path(str(p),run_name='pure_controls'); plan=pathlib.Path(__import__('sys').argv[1]).read_bytes(); keys=[x.split('\t')[0] for x in plan.decode().splitlines()]; cols=m['COLUMNS']; verify=m['verify_rows']; H=lambda x:hashlib.sha256(x).hexdigest()
rows=[[k,'-','UNKNOWN_no_matching_loaded_registered_room']+['-']*9 for k in keys]
def envelope(rows):return {'name':m['NAME'],'schema':m['SCHEMA'],'plan_sha256':m['PLAN_SHA'],'row_count':len(rows),'rows_sha256':H(('\n'.join([m['HEADER'],*['\t'.join(x) for x in rows]])+'\n').encode()),'columns':cols,'rows':[dict(zip(cols,x)) for x in rows]}
def check(name,rows,expected=True,roots=1,mut=None):
    e=envelope(rows);e=mut(e) if mut else e
    try:verify(e,plan,roots);got=True
    except ValueError:got=False
    assert got==expected,name;print(name,'PASS')
check('all unknown',rows,roots=0)
positive=copy.deepcopy(rows);positive[0]=[keys[0],'0','observed_reference','3','single','present','3','matches_ordinal','observed_public_state','same_typed_reference','0','3f800000'];check('observed exact typed synthetic',positive)
unbound=copy.deepcopy(rows);unbound[0]=[keys[0],'0','observed_reference','-1','single','absent','-','UNKNOWN_unbound_effective_owner','UNKNOWN_unbound_effective_owner','-','-','-'];check('observed absent membership',unbound)
mismatch=copy.deepcopy(rows);mismatch[0]=[keys[0],'0','observed_reference','3','single','present','4','mismatch_ordinal_HOLD','UNKNOWN_component_index_mismatch','-','-','-'];check('index mismatch held',mismatch)
wrapper=copy.deepcopy(rows);wrapper[0]=[keys[0],'0','observed_reference','3','single','present','3','matches_ordinal','UNKNOWN_public_wrapper_reference','mismatch_or_absent','-','-'];check('wrapper mismatch held',wrapper)
for name,base,field,value in [('nonfinite',positive,11,'7f800000'),('bad bool',positive,10,'2'),('owner wrong',positive,4,'UNKNOWN_other_not_read'),('ordinal mismatch state',positive,3,'4'),('unknown polluted',rows,11,'3f800000'),('mismatch polluted',mismatch,10,'0'),('wrapper polluted',wrapper,11,'3f800000'),('bad room',positive,1,'1')]:
    bad=copy.deepcopy(base);bad[0][field]=value;check(name,bad,False)
check('missing row',rows[:-1],False);check('wrong roster key',[rows[1],*rows[1:]],False);check('wrong digest',positive,False,mut=lambda e:{**e,'rows_sha256':'0'*64})
print('16/16 synthetic controls only; no runtime')