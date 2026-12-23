"""Read the documented Mirror identity envelope on five sealed ordinary PB2 authored targets.
No role/object scans, no generated Mirror state or RPC discovery. Private output only.
"""
import argparse
import hashlib
import importlib.metadata
import json
from pathlib import Path
import sys

KEYS = (394515, 395488, 407850, 415238, 418508)
ROOM = "sharedassets2.assets"
META = "globalgamemanagers.assets"
ORIGIN = "ce18406749d84ac072a3cad70aa76e4b06a579b368b5e00ef9bc283c4da84572"
INVENTORY = "806784f116f23433e70e079418ac9c6216af2b4dbf5f7b1cf153b91d052ebd2e"
REFS = ("mscorlib.dll","netstandard.dll","System.Runtime.dll","UnityEngine.dll","UnityEngine.CoreModule.dll","Mirror.dll")
FIELDS = (("PPtr<GameObject>","m_GameObject"),("UInt8","m_Enabled"),("PPtr<MonoScript>","m_Script"),
          ("string","m_Name"),("UInt64","sceneId"),("unsigned int","_assetId"),("UInt8","serverOnly"),
          ("int","visible"),("UInt8","hasSpawned"))
def guard(ok, message):
    if not ok:
        raise ValueError(message)
def sha(raw):
    return hashlib.sha256(raw).hexdigest()
def pinned(path, pin):
    raw=path.read_bytes()
    guard(sha(raw)==pin, "Mismatched source digest: "+path.name)
    return raw
def uint(n, size):
    guard(type(n) is int and 0<=n<1<<size, "Invalid unsigned value")
    return n
def flag(value):
    guard(type(value) in (bool,int) and value in (0,1), "Invalid flag")
    return bool(value)
def check_layout(layout):
    guard(tuple(layout)==FIELDS, "Not the approved PB2 ordinary Mirror serialization layout")
def envelope(tree, game_id, script_ptr):
    guard(set(tree)=={name for _,name in FIELDS}, "Incomplete or unexpected serialized keys")
    def eqptr(actual,expected):
        from UnityPy.classes import PPtr
        if isinstance(actual,PPtr):
            actual={'m_FileID':actual.m_FileID,'m_PathID':actual.m_PathID}
        return isinstance(actual,dict) and set(actual)=={'m_FileID','m_PathID'} and all(type(actual[k]) is int for k in actual) and (actual['m_FileID'],actual['m_PathID'])==expected
    guard(eqptr(tree['m_GameObject'],(0,game_id)) and eqptr(tree['m_Script'],script_ptr), f"Wrong identity owner or type: {tree['m_GameObject']!r} / {game_id!r}; {tree['m_Script']!r} / {script_ptr!r}")
    guard(type(tree['visible']) is int and -(1<<31)<=tree['visible']<1<<31, "Invalid visibility ordinal")
    flag(tree['hasSpawned']) # serialized standard field; not a runtime spawn proof
    return {'authored_scene_id_hex':format(uint(tree['sceneId'],64),'016X'),'authored_asset_id':uint(tree['_assetId'],32),
            'authored_server_only':flag(tree['serverOnly']),'authored_visibility_raw':tree['visible'],'authored_enabled':flag(tree['m_Enabled'])}
def _open(reference):
    import UnityPy
    from UnityPy.helpers.TypeTreeGenerator import TypeTreeGenerator
    guard(UnityPy.__version__=='1.25.0' and importlib.metadata.version("TypeTreeGeneratorAPI")=='0.0.10',"Unexpected reader version")
    inv=json.loads(pinned(reference/'inventory.json',INVENTORY))
    guard(int(inv['steamBuildId'])==27538155 and int(inv['steamAppId'])==996560,'Wrong Steam source')
    pins={}; loaded={}
    def read(rel):
        matches=[row for row in inv['files'] if row['path']==rel]
        guard(len(matches)==1,'Ambiguous input identity')
        pins[rel]=matches[0]['sha256'].lower()
        return pinned(reference/rel,pins[rel])
    # Explicit reference list: no load_local_game/load_local_dll_folder and no original game code.
    for name in (ROOM,META):
        rel='SCPSL_Data/'+name
        # Avoid implicit path loading: give UnityPy only one pinned byte stream.
        env=UnityPy.load(read(rel))
        guard(len(env.files)==1,'Expected one serialized input')
        loaded[name]=next(iter(env.files.values()))
    source=loaded[ROOM];scripts=loaded[META];version=str(source.unity_version)
    guard(str(scripts.unity_version)==version,'Unity input revisions disagree')
    gen=TypeTreeGenerator(version)
    for name in REFS:
        gen.load_dll(read('SCPSL_Data/Managed/'+name))
    node=gen.get_nodes_up('Mirror.dll','Mirror.NetworkIdentity')
    check_layout([(c.m_Type,c.m_Name) for c in node.m_Children])
    return source,scripts,version,node,pins

def _read(source,scripts,node,pathid):
    obj=source.objects[pathid];guard(obj.type.name=='MonoBehaviour','Not an identity component')
    head=obj.parse_monobehaviour_head();ptr=head.m_Script
    guard(1<=ptr.m_FileID<=len(source.externals) and source.externals[ptr.m_FileID-1].path==META,'Not the expected MonoScript source')
    sc=scripts.objects[ptr.m_PathID];guard(sc.type.name=='MonoScript','Not a MonoScript')
    cls=sc.read()
    guard(cls.m_AssemblyName in ('Mirror','Mirror.dll') and (cls.m_Namespace,cls.m_ClassName)==('Mirror','NetworkIdentity'),'Wrong explicitly requested class')
    go_id=head.m_GameObject.m_PathID;go_key=f'{ROOM}:{go_id}'
    guard(head.m_GameObject.m_FileID==0,'Wrong authored owner')
    go=source.objects[go_id];guard(go.type.name=='GameObject','Wrong owner kind')
    native=go.read()
    guard(sum(x.component.m_FileID==0 and x.component.m_PathID==pathid for x in native.m_Component)==1,'Owner back-reference not unique')
    from UnityPy.helpers.Tpk import get_typetree_node
    native_mb=get_typetree_node(obj.class_id,obj.version)
    guard(tuple((c.m_Type,c.m_Name) for c in native_mb.m_Children)==FIELDS[:4], 'Unity version header differs')
    # UnityPy native MonoBehaviour prefix is authoritative for the exact file version.
    # Generated prefix currently omits m_Enabled alignment; without this the script PPtr is wrong.
    node.m_Children=list(native_mb.m_Children)+list(node.m_Children[4:])
    fields=envelope(obj.read_typetree(nodes=node,check_read=True),go_id,(ptr.m_FileID,ptr.m_PathID))
    return native,dict(script_assembly_declared=cls.m_AssemblyName,source_key=f'{ROOM}:{pathid}',game_object_key=go_key,**fields)

def export(reference,prior):
    prior_index={row['source_key']:row for row in json.loads(pinned(prior,ORIGIN))['rows']}
    source,scripts,version,node,pins=_open(reference)
    rows=[]
    for pathid in KEYS:
        old=prior_index[f'{ROOM}:{pathid}']
        native,row=_read(source,scripts,node,pathid)
        guard(native.m_Name==old['object'] and row['game_object_key']==old['game_object_key'],'Sealed owner differs')
        rows.append(dict(root=old['prefab'],path=old['path'],**row))
    return {'format':'pb2-ordinary-authored-mirror-five-v1','complete_runtime':False,'complete_templates':False,
        'steam_build':27538155,'scope':'Windows authored serialized Mirror.NetworkIdentity fields at five explicitly admitted source IDs; not Linux path IDs, runtime NetIDs, serialized behaviour tables/initial state or a full catalogue.',
        'source_cohort_sha256':ORIGIN,'inventory_sha256':INVENTORY,'unity_version':version,'inputs_sha256':pins,'rows':rows}
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('reference',type=Path);p.add_argument('prior',type=Path);p.add_argument('output',type=Path);a=p.parse_args()
    result=export(a.reference,a.prior)
    with a.output.open('x',encoding='utf-8',newline='\n') as f:
        f.write(json.dumps(result,sort_keys=True,indent=2)+'\n')
