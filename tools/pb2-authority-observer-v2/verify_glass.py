"""Independent exact33 scoped glass module row verifier; no stock/private data reads."""
import collections, hashlib, math, re, struct
NAME='GlassPublicState'; SCHEMA='pb2-ready-glass-public-state-v1'
PLAN_SHA='148eeb1d8cb12ac113829d3dc7839db04e1aaf22f659dcc6e9113737ec8ab36d'
HEADER='plan_component_key\tloaded_room_ordinal\toutcome\towner_array_ordinal\teffective_owner_ref\teffective_owner_array_membership\tcomponent_index_u8\tindex_comparison\tstate_status\tpublic_wrapper_reference\tis_broken_public_bool\thealth_public_f32_bits_hex'
COLUMNS=HEADER.split('\t'); CANCELLED_ROOT={'UNKNOWN_no_matching_loaded_registered_room','UNKNOWN_nonunique_loaded_registered_room'}
OTHER_UNKNOWN={'UNKNOWN_path_not_unique_or_absent','UNKNOWN_inactive_target','UNKNOWN_nonunique_known_reference','UNKNOWN_owner_array_unavailable','UNKNOWN_repeated_reference'}
def need(ok,why):
    if not ok: raise ValueError(why)
def sha(b):return hashlib.sha256(b).hexdigest()
def num(s,lo,hi):
    need(type(s) is str and re.fullmatch(r'0|[1-9][0-9]*|-1',s) is not None,'canonical integer token')
    n=int(s);need(lo<=n<=hi,'bounded integer token');return n

def verify_rows(module_obj,plan_bytes,active_roots):
    need(type(active_roots) is int and 0<=active_roots<=8192,'active root bound')
    need(type(plan_bytes) is bytes and len(plan_bytes)==3386 and sha(plan_bytes)==PLAN_SHA and plan_bytes.endswith(b'\n') and b'\r' not in plan_bytes,'exact planned target bytes')
    plan=[x.split('\t') for x in plan_bytes.decode('utf-8').splitlines()];need(len(plan)==33 and all(len(x)==4 and all(x) for x in plan),'plan grammar');keys=[x[0] for x in plan];need(keys==sorted(keys) and len(set(keys))==33,'unique plan keys/order')
    m=module_obj;need(type(m) is dict and set(m)=={'name','schema','plan_sha256','row_count','rows_sha256','columns','rows'},'exact module envelope')
    need(m['name']==NAME and m['schema']==SCHEMA and m['plan_sha256']==PLAN_SHA and m['columns']==COLUMNS and type(m['row_count']) is int and m['row_count']==33 and type(m['rows']) is list and len(m['rows'])==33,'exact plan/module/row count')
    canonical=[];results=[];counts=collections.Counter()
    for key,row in zip(keys,m['rows']):
        need(type(row) is dict and tuple(row)==tuple(COLUMNS),'exact canonical column roster')
        fields=list(row.values());need(all(type(v) is str and 0<len(v)<=1024 and '\t' not in v and '\r' not in v and '\n' not in v for v in fields),'safe exact tokens')
        canonical.append('\t'.join(fields));k,r,out,a,o,membership,index,comparison,state,wrapper,broken,health=fields
        need(k==key,'exact ordered plan coverage'); typed={'plan_component_key':k,'outcome':out,'state_status':None,'literal_wire_correspondence':'HOLD','effective_owner_registration':'HOLD'}
        if out in CANCELLED_ROOT:
            need(r=='-' and fields[3:]==['-']*9,'unknown root carries observation');counts[out]+=1;results.append(typed);continue
        room=num(r,0,active_roots-1);typed['loaded_room_ordinal']=room
        if out in OTHER_UNKNOWN:
            need(fields[3:]==['-']*9,'unknown target carries observation');counts[out]+=1;results.append(typed);continue
        need(out=='observed_reference','unsupported outcome');ordinal=num(a,-1,1023)
        need(o in ('single','UNKNOWN_absent','UNKNOWN_other_not_read'),'invalid effective owner status');want=('present' if ordinal>=0 else 'absent') if o=='single' else 'UNKNOWN';need(membership==want,'reference/membership contradiction')
        typed.update(owner_array_ordinal=ordinal,effective_owner_ref=o,effective_owner_array_membership=membership,state_status=state)
        if membership!='present':
            need(index=='-' and comparison=='UNKNOWN_unbound_effective_owner' and state=='UNKNOWN_unbound_effective_owner' and (wrapper,broken,health)==('-','-','-'),'unbound owner exposes state')
        else:
            actual=num(index,0,255);typed.update(component_index_u8=actual,index_comparison=comparison)
            if actual!=ordinal:
                need(comparison=='mismatch_ordinal_HOLD' and state=='UNKNOWN_component_index_mismatch' and (wrapper,broken,health)==('-','-','-'),'component-index mismatch exposes state')
            else:
                need(comparison=='matches_ordinal','index comparison contradiction')
                # Exact source key uniqueness plus runtime physical claim occurs inside the module.
                # The verifier checks typed equality and never equates individual distinct owners merely by local ordinal.
                if state=='UNKNOWN_public_wrapper_reference':
                    need(wrapper=='mismatch_or_absent' and (broken,health)==('-','-'),'mismatched wrapper exposes state')
                elif state=='UNKNOWN_nonfinite_public_health':
                    need(wrapper=='same_typed_reference' and (broken,health)==('-','-'),'nonfinite state exposes values')
                else:
                    need(state=='observed_public_state' and wrapper=='same_typed_reference' and broken in ('0','1') and re.fullmatch('[0-9a-f]{8}',health),'public state shape or wrapper mismatch')
                    h=struct.unpack('>f',bytes.fromhex(health))[0];need(math.isfinite(h),'nonfinite public health forbidden')
                    typed.update(public_wrapper_reference=wrapper,is_broken_public_bool=(broken=='1'),health_public_f32_bits_hex=health,health_public_value=h)
        if wrapper!='-':typed['public_wrapper_reference']=wrapper
        counts[state]+=1;results.append(typed)
    expected=sha(('\n'.join([HEADER,*canonical])+'\n').encode('utf-8'));need(m['rows_sha256']==expected,'canonical exact row digest')
    return {'scope':'exact33 public glass Ready gameplay alias only','plan_sha256':PLAN_SHA,'rows_sha256':expected,'row_count':33,'observed_public_state':counts['observed_public_state'],'outcomes':dict(sorted(counts.items())),'rows':results,'authority':'HOLD','complete_runtime':False,'independent_pair_admission':False,'literal_wire_correspondence':'HOLD','world_or_client_parity':'NOT_RUN'}