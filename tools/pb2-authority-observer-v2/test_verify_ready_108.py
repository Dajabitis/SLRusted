"""Synthetic only: strict combined Ready evidence shape on exact sealed 108-plan."""
import importlib.util,pathlib,sys,unittest
spec=importlib.util.spec_from_file_location('ready_verify',pathlib.Path(__file__).with_name('verify_ready_108.py'));v=importlib.util.module_from_spec(spec);spec.loader.exec_module(v)
PLAN=pathlib.Path(sys.argv.pop(1)).read_bytes();TARGETS=v.parse_plan(PLAN)
RUN='11111111-1111-1111-1111-111111111111';MVID='22222222-2222-2222-2222-222222222222';NA=v.NA
D=next(k for k,(f,e) in TARGETS.items() if f=='breakable' and e=='unique');E=next(k for k,(f,e) in TARGETS.items() if f=='elevator' and e=='unique');C=next(k for k,(f,e) in TARGETS.items() if f=='checkpoint');W=next(k for k,(f,e) in TARGETS.items() if f=='wallable');G=next(k for k,(f,e) in TARGETS.items() if f=='emergency');AMB=next(k for k,(f,e) in TARGETS.items() if e=='ambiguous');S=next(k for k,(f,e) in TARGETS.items() if f=='breakable_single')

def unknown(key,reason,ordinal='-'):
    return '\t'.join((key,str(ordinal),reason,*('-' for _ in range(14))))
def observed(key,ordinal=0,a=1,b=None,owner=None,member='present',index=None,comparison=None,status=None,values=None):
    family=TARGETS[key][0];dual=family in v.DUAL
    if b is None:b=0 if dual else NA
    if owner is None:owner='child' if dual else 'single'
    effective=a if owner in ('parent','single') else b if owner=='child' else -1
    if index is None:index=effective if member=='present' else '-'
    if comparison is None:comparison=('matches_ordinal' if index==effective else 'mismatch_ordinal_HOLD') if member=='present' else 'UNKNOWN_unbound_effective_owner'
    if status is None:status='observed_public_state' if comparison=='matches_ordinal' else 'UNKNOWN_component_index_mismatch' if comparison=='mismatch_ordinal_HOLD' else 'UNKNOWN_unbound_effective_owner'
    if values is None:
        vv={'breakable':(0,0,0,1,NA,NA,NA),'breakable_single':(0,0,0,1,NA,NA,NA),'elevator':(0,0,0,NA,NA,NA,NA),'checkpoint':(NA,NA,NA,NA,2,NA,NA),'wallable':(NA,NA,NA,NA,NA,3,NA),'emergency':(NA,NA,NA,NA,NA,NA,1)}
        values=vv[family] if status=='observed_public_state' else ('-',)*7
    return '\t'.join(map(str,(key,ordinal,'observed_reference',a,b,owner,member,index,comparison,status,*values)))
def sample(replacements=None,extra=()):
    rows=[(replacements or {}).get(key,unknown(key,'UNKNOWN_authored_collision' if e=='ambiguous' else 'UNKNOWN_no_matching_loaded_registered_room')) for key,(f,e) in TARGETS.items()];rows.extend(extra)
    game,ver,mirror=v.MODULES['linux'];head='\t'.join([v.SCHEMA,v.VERSION,'MapGenerated>WaitingForPlayers',RUN,MVID,game,v.API,ver,mirror,'linux',v.PLAN_SHA])
    return ('\n'.join([head,v.HEADER,*sorted(rows),f'totals\t108\t2\t{len(rows)}\t2\t0'])+'\n').encode()
class Controls(unittest.TestCase):
    def checked(self,raw,plan=PLAN):return v.verify(raw,plan,RUN,MVID,'linux')
    def row(self,k,line):return self.checked(sample({k:line}))['targets'][k]['observations'][0]
    def rejects(self,k,line):
        with self.assertRaises((ValueError,TypeError)):self.checked(sample({k:line}))
    def test_all_unknown(self):
        r=self.checked(sample());self.assertEqual(r['authority'],'HOLD');self.assertFalse(r['complete_runtime']);self.assertEqual(sum(f['planned'] for f in r['family_totals'].values()),108)
    def test_dual_child_exact_index(self):
        r=self.row(D,observed(D));self.assertEqual((r['owner_a_array_index'],r['owner_b_array_index'],r['component_index'],r['index_comparison']),(1,0,0,'matches_ordinal'));self.assertTrue(r['public_state']['breakable_is_destroyed_public'])
    def test_dual_parent_exact_index(self):self.assertEqual(self.row(E,observed(E,owner='parent'))['component_index'],1)
    def test_single_checkpoint_enum_number(self):
        r=self.row(C,observed(C,values=(NA,NA,NA,NA,-300,NA,NA)));self.assertEqual(r['public_state']['checkpoint_sequence_public_enum_number'],-300);self.assertEqual(r['owner_b_array_index'],NA)
    def test_single_wallable_byte(self):self.assertEqual(self.row(W,observed(W,values=(NA,NA,NA,NA,NA,255,NA)))['public_state']['wallable_bitmask_public_byte'],255)
    def test_single_emergency_alias(self):self.assertTrue(self.row(G,observed(G))['public_state']['emergency_engaged_public_bool'])
    def test_breakable_single_owner(self):
        r=self.row(S,observed(S));self.assertEqual(r['effective_owner'],'single');self.assertEqual(r['owner_b_array_index'],NA);self.assertEqual(r['component_index'],1);self.assertTrue(r['public_state']['breakable_is_destroyed_public'])
    def test_breakable_single_not_dual(self):self.rejects(S,observed(S,owner='child',b=0,index=0))
    def test_breakable_single_unbound_no_state(self):self.assertIsNone(self.row(S,observed(S,a=-1,member='absent'))['public_state'])
    def test_elevator_destroyed_not_applicable(self):self.assertEqual(self.row(E,observed(E))['public_state']['breakable_is_destroyed_public'],NA)
    def test_real_mismatch_kept(self):
        r=self.checked(sample({D:observed(D,index=9)}));q=r['targets'][D]['observations'][0];self.assertEqual(q['component_index'],9);self.assertEqual(q['owner_b_array_index'],0);self.assertEqual(q['index_comparison'],'mismatch_ordinal_HOLD');self.assertIsNone(q['public_state']);self.assertEqual(r['index_observation_status'],'HOLD_mismatch_observed')
    def test_single_mismatch_kept(self):self.assertEqual(self.row(G,observed(G,index=255))['index_comparison'],'mismatch_ordinal_HOLD')
    def test_mismatch_status_not_normalized(self):self.rejects(D,observed(D,index=9,comparison='matches_ordinal'))
    def test_ordinal_match_cannot_claim_mismatch(self):self.rejects(D,observed(D,index=0,comparison='mismatch_ordinal_HOLD'))
    def test_mismatch_cannot_claim_state(self):self.rejects(C,observed(C,index=2,status='observed_public_state'))
    def test_unbound_known_owner(self):
        r=self.row(C,observed(C,a=-1,member='absent'));self.assertIsNone(r['public_state']);self.assertIsNone(r['component_index'])
    def test_other_owner_not_read(self):self.assertIsNone(self.row(D,observed(D,owner='UNKNOWN_other_not_read',member='UNKNOWN'))['component_index'])
    def test_absent_owner_not_read(self):self.assertIsNone(self.row(G,observed(G,owner='UNKNOWN_absent',member='UNKNOWN'))['public_state'])
    def test_unbound_index_refused(self):self.rejects(C,observed(C,a=-1,member='absent',index=0))
    def test_unbound_values_refused(self):self.rejects(D,observed(D,owner='UNKNOWN_other_not_read',member='UNKNOWN',status='observed_public_state'))
    def test_forged_membership_refused(self):self.rejects(C,observed(C,a=-1,member='present',index=0))
    def test_wrong_owner_family_refused(self):self.rejects(C,observed(C,owner='parent'))
    def test_single_B_not_applicable(self):self.rejects(C,observed(C,b=0))
    def test_actual_byte_overflow(self):self.rejects(G,observed(G,index=256))
    def test_array_ordinal_overflow(self):self.rejects(C,observed(C,a=1024,index=0))
    def test_family_field_not_applicable(self):self.rejects(W,observed(W,values=(NA,NA,NA,NA,0,1,NA)))
    def test_public_state_bounds(self):
        self.rejects(D,observed(D,values=(1,65536,0,0,NA,NA,NA)));self.rejects(W,observed(W,values=(NA,NA,NA,NA,NA,256,NA)));self.rejects(G,observed(G,values=(NA,NA,NA,NA,NA,NA,2)));self.rejects(C,observed(C,values=(NA,NA,NA,NA,2**63,NA,NA)))
    def test_unknown_has_no_evidence(self):self.rejects(C,unknown(C,'UNKNOWN_inactive_target',0).replace('\t-\t-\t-\t-\t-\t-\t-', '\t-\t-\t-\t-\t0\t-\t-',1))
    def test_path_reason_exact_single_vs_dual(self):
        self.row(C,unknown(C,'UNKNOWN_path_missing_segment_NOT_APPLICABLE',0));self.row(D,unknown(D,'UNKNOWN_path_missing_segment_present',0));self.rejects(C,unknown(C,'UNKNOWN_path_missing_segment_present',0));self.rejects(D,unknown(D,'UNKNOWN_path_missing_segment_NOT_APPLICABLE',0))
    def test_collision_never_queried(self):self.rejects(AMB,observed(AMB))
    def test_dedup_row_rejected(self):
        o=observed(C);self.assertRaises(ValueError,self.checked,sample({C:o},[o]))
    def test_unmatched_and_observed_rejected(self):self.assertRaises(ValueError,self.checked,sample(extra=[observed(C)]))
    def test_actual_per_instance_values_retained(self):
        r=self.checked(sample({W:observed(W,ordinal=0)},[observed(W,ordinal=1,values=(NA,NA,NA,NA,NA,4,NA))]));self.assertEqual([x['public_state']['wallable_bitmask_public_byte'] for x in r['targets'][W]['observations']],[3,4])
    def test_changed_plan_refused(self):self.assertRaises(ValueError,self.checked,sample(),PLAN+b'\n')
    def test_barrier_refused(self):self.assertRaises(ValueError,self.checked,sample().replace(b'MapGenerated>WaitingForPlayers',b'MapGenerated'))
if __name__=='__main__':unittest.main()
