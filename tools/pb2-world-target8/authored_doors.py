"""Check three documented, exact gate/door types on the eight tagged ordinary PB2 GameObjects only."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path

def read_module(path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result

def project(reference, derived, sealed, ordinary_cryo_only=False):
    tool = read_module(Path(__file__).resolve().parents[1]/"asset-extract"/"ordinary_world46.py")
    plan = read_module(Path(__file__).with_name("derive_plan.py"))
    raw = sealed.read_bytes()
    targeted = {r.split("\t")[0] for r in plan.derive(raw).decode().splitlines()}
    if ordinary_cryo_only: targeted = {"sharedassets2.assets:395488"}
    earlier = tool.index(json.loads(raw)["rows"])
    inputs = [tool.read_pinned((reference if i<2 else derived)/name,pin) for i,(name,pin) in enumerate(tool.INPUT_PINS.items())]
    inv, ver, ledger, classifier, mapping = inputs
    tool.check(inv["steamBuildId"] == str(tool.BUILD) or inv["steamBuildId"] == tool.BUILD, "Wrong dedicated build")
    tool.check(ver["effectiveVersion"] == tool.VERSION and ver["steamBuildId"] == tool.BUILD, "Wrong game")
    import UnityPy
    tool.check(UnityPy.__version__ == "1.25.0", "Use the reviewed public-header reader")
    files, hashes = [], {}
    for name in (tool.ROOM_ASSET, tool.SCRIPT_ASSET):
        rel = "SCPSL_Data/"+name
        source = reference/rel
        pin = tool.one((r for r in inv["files"] if r["path"] == rel), "inventory pin")["sha256"].lower()
        tool.check(tool.digest(source) == pin, "File provenance mismatch")
        hashes[rel] = pin
        file = tool.one(UnityPy.load(str(source)).files.values(), "serialized file")
        tool.check(file.name == name, "Wrong serialized file")
        files.append(file)
    allowed = ("BlastDoor","Interactables.Interobjects.BasicDoor","Interactables.Interobjects.PryableDoor")
    if ordinary_cryo_only: allowed = ("Interactables.Interobjects.CheckpointDoor","Interactables.Interobjects.DummyDoor")
    tool.ROLES.update({n:"direct authored public door type" for n in allowed})
    reader = tool.AssetHeaders(*files)
    results = []
    for key,ref,anchor in tool.cohort(ledger,classifier,mapping["rooms"]):
        if key not in targeted: continue
        row = reader.project(key,ref,anchor)
        old = earlier[key]
        tool.check(all(row[k]==old[k] for k in ("path","game_object_key","room_key","prefab")), "Owner changed")
        hits = [c for c in row["components"] if c.get("type") in allowed]
        results.append({"authored_source":key,"matched_exact":[{"type":c["type"],"component_key":c["source_key"]} for c in hits],"unreviewed_direct_mono":row["unreviewed_mono_count"]})
    tool.check(len(results)==len(targeted), "Incomplete targeted read")
    return {"build":tool.BUILD,"source_sha256":plan.SOURCE,"input_sha256":hashes,"allowed_exact_names":allowed,"requested_authored_keys":sorted(targeted),
            "classes_checked":"Exact public script names on authored direct components only; absence does not rule out a subclass or live-added component.",
            "complete_runtime":False,"rows":results}

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ("reference","derived","sealed","out"): parser.add_argument("--"+key,required=True,type=Path)
    parser.add_argument("--ordinary-cryo-only",action="store_true",help="Only matched ordinary HCZ_939 cryo object; no seasonal objects.")
    a=parser.parse_args()
    result=project(a.reference,a.derived,a.sealed,a.ordinary_cryo_only)
    with a.out.open("x",encoding="utf-8",newline="\n") as f: json.dump(result,f,indent=2);f.write("\n")
