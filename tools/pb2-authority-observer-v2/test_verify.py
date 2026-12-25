"""Synthetic structured JSON envelope controls only; no original game or compiler."""
import copy,hashlib,importlib.util,json,pathlib,sys,unittest
spec=importlib.util.spec_from_file_location('authority_verify',pathlib.Path(__file__).with_name('verify.py'));a=importlib.util.module_from_spec(spec);spec.loader.exec_module(a);v=a.v
PLAN=pathlib.Path(sys.argv.pop(1)).read_bytes();GLASS_PLAN=pathlib.Path(sys.argv.pop(1)).read_bytes();TARGETS=v.parse_plan(PLAN);GV=a.glassv;GLASS_KEYS=[x.split('\t')[0] for x in GLASS_PLAN.decode().splitlines()];RUN='11111111-1111-1111-1111-111111111111';MVID='22222222-2222-2222-2222-222222222222'
FIELDS=v.HEADER.split('\t');C=next(k for k,(f,e) in TARGETS.items() if f=='checkpoint')
def make():
    g,ver,mirror=v.MODULES['linux'];lines=sorted('\t'.join([k,'-','UNKNOWN_authored_collision' if e=='ambiguous' else 'UNKNOWN_no_matching_loaded_registered_room',*(['-']*14)]) for k,(f,e) in TARGETS.items());rows=[dict(zip(FIELDS,line.split('\t'))) for line in lines]
    m={'name':'IdentityInitialState','schema':v.SCHEMA,'plan_sha256':v.PLAN_SHA,'row_count':108,'rows_sha256':'','columns':FIELDS[:],'rows':rows};seal(m)
    return {'format':'pb2-authority-observer-v1','build_id':27538155,'game_version':v.VERSION,'phase':'MapGenerated>WaitingForPlayers','run_guid':RUN,'captured_utc_iso':'2026-12-25T18:00:00.0000000Z','observed_map_generation_sequence':1,'phase_sequence':2,'phase_receipt_id':RUN+'#map1#ready2','observer_mvid':MVID,'game_mvid':g,'api_mvid':v.API,'version_mvid':ver,'mirror_mvid':mirror,'platform':'linux','registered_rooms':2,'active_roots':2,'excluded':0,'complete_runtime':False,'independent_pair_admission':False,'authority':'HOLD','modules':[m,glass_unknown()]}
def glass_unknown():
    columns=GV.COLUMNS;rows=[dict(zip(columns,[k,'-','UNKNOWN_no_matching_loaded_registered_room',*(['-']*9)])) for k in GLASS_KEYS]
    canonical=('\n'.join([GV.HEADER,*['\t'.join(row[k] for k in columns) for row in rows]])+'\n').encode()
    return {'name':GV.NAME,'schema':GV.SCHEMA,'plan_sha256':GV.PLAN_SHA,'row_count':33,'rows_sha256':hashlib.sha256(canonical).hexdigest(),'columns':columns,'rows':rows}
def seal(m):
    m['rows'].sort(key=lambda row:'\t'.join(row[k] for k in FIELDS));m['row_count']=len(m['rows']);m['rows_sha256']=hashlib.sha256(('\n'.join([v.HEADER,*['\t'.join(row[k] for k in FIELDS) for row in m['rows']]])+'\n').encode()).hexdigest()
def raw(x):return (json.dumps(x,ensure_ascii=False,separators=(',',':'))+'\n').encode()
class Controls(unittest.TestCase):
    def checked(self,j):return a.verify(raw(j),PLAN,GLASS_PLAN,RUN,MVID,'linux')
    def rejected(self,j):
        with self.assertRaises((ValueError,TypeError,KeyError)):self.checked(j)
    def test_exact_unknown_envelope(self):
        r=self.checked(make());self.assertEqual(r['authority'],'HOLD');self.assertFalse(r['complete_runtime']);self.assertEqual(r['not_observed_modules'],['World','Gameplay','Lifecycle','Physics','PedestalLockerDrawer']);self.assertEqual(len(r['modules']['IdentityInitialState']['receipt']['targets']),108);self.assertEqual(r['modules']['GlassPublicState']['receipt']['row_count'],33)
    def test_exact_public_checkpoint(self):
        j=make();m=j['modules'][0];row=next(r for r in m['rows'] if r['plan_component_key']==C);row.update(dict(zip(FIELDS,[C,'0','observed_reference','1','NOT_APPLICABLE','single','present','1','matches_ordinal','observed_public_state',*(['NOT_APPLICABLE']*4),'2','NOT_APPLICABLE','NOT_APPLICABLE'])));seal(m)
        q=self.checked(j)['modules']['IdentityInitialState']['receipt']['targets'][C]['observations'][0];self.assertEqual(q['component_index'],1);self.assertEqual(q['public_state']['checkpoint_sequence_public_enum_number'],2)
    def test_duplicate_json_field(self):
        data=raw(make()).replace(b'"authority":"HOLD"',b'"authority":"HOLD","authority":"HOLD"',1)
        with self.assertRaises(ValueError):a.verify(data,PLAN,GLASS_PLAN,RUN,MVID,'linux')
    def test_wrong_digest(self):j=make();j['modules'][0]['rows_sha256']='0'*64;self.rejected(j)
    def test_unknown_module_rejected(self):j=make();j['modules'].append(copy.deepcopy(j['modules'][0]));self.rejected(j)
    def test_glass_digest_independently_rejected(self):j=make();j['modules'][1]['rows_sha256']='0'*64;self.rejected(j)
    def test_cross_module_substitution_rejected(self):j=make();j['modules'][0],j['modules'][1]=j['modules'][1],j['modules'][0];self.rejected(j)
    def test_bad_glass_unknown_pollution_even_valid_digest(self):
        j=make();m=j['modules'][1];m['rows'][0]['health_public_f32_bits_hex']='00000000';m['rows_sha256']=hashlib.sha256(('\n'.join([GV.HEADER,*['\t'.join(r[k] for k in GV.COLUMNS) for r in m['rows']]])+'\n').encode()).hexdigest();self.rejected(j)
    def test_module_removed_rejected(self):j=make();j['modules']=[];self.rejected(j)
    def test_authority_promotion_rejected(self):j=make();j['independent_pair_admission']=True;self.rejected(j)
    def test_wrong_phase(self):j=make();j['phase']='MapGenerated';self.rejected(j)
    def test_invalid_utc_time(self):j=make();j['captured_utc_iso']='2026-13-25T18:00:00.0000000Z';self.rejected(j)
    def test_wrong_observer_sequence(self):j=make();j['observed_map_generation_sequence']=2;self.rejected(j)
    def test_duplicate_phase_id(self):j=make();j['phase_receipt_id']=RUN+'#map2#ready2';self.rejected(j)
    def test_wrong_mvid(self):j=make();j['mirror_mvid']=RUN;self.rejected(j)
    def test_wrong_count(self):j=make();j['active_roots']=True;self.rejected(j)
    def test_wrong_row_columns(self):j=make();j['modules'][0]['rows'][0]['extra']='unknown';self.rejected(j)
    def test_module_verifier_not_weakened(self):
        j=make();m=j['modules'][0];row=next(r for r in m['rows'] if r['plan_component_key']==C);row['component_index_u8']='1';seal(m);self.rejected(j)
if __name__=='__main__':unittest.main()
