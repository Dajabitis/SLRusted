
"""Score nine exact, offline 5750 BeforeDamage test-bridge arms; no production route."""
import argparse
import ctypes
import json
from pathlib import Path
import re
import shutil
import subprocess
import time

from boot_provenance import boot_environment, read_object, sha, verify_inputs

OLD = Path("D:/SLRusted-Alpha6-Pixel-BeforeDamage-Install-Evidence-df2004cc")
D5 = Path("D:/SLRusted-Alpha6-Pixel-Internal-Regression-Worker-ValidationPlan")
PRACTICE = Path("D:/SLRusted-Alpha5-PB1-PostQA-Release-ff4702a6/data")
ARCHIVE = OLD/"input-manifest.json"
CURRENT = D5/"focused/input-manifest.json"
ARCHIVE_SHA = "1e0683be0ec5147b117d2aac29a54631668b691d00edce568616eaf0e77904cb"
CURRENT_SHA = "0c275e8de9ffef7dc60dd961863708f9bac38745040ed2168096f9448b77830e"
FIXTURE_SHA = "eee199bffed3ca1b038dff7b76227c27cb0fbce934ac61f904aa34d79f366039"
NETHOST_SHA = "3ca501d18c9ac2c5ca5ad838b0b9bf6c410e130390646919625547763de61c78"
BASE = "5750e059c57ae00cb2f71b5ecab6ca70e090f50e"
DATA_FILES = {"schema/schema.json","world/identities.json","world/mapgen.json","world/roles.json","world/items.json"}
CASE = ("slforge::tests::public_api::before_damage_optin::"
        "before_damage_optin_rejects_bad_managed_proposal_atomically")
SOURCE = Path(__file__).resolve().parents[3]
ARMS = {
    # product, raw offer (extent, before, Drop), managed count, actual invalid reply count
    "named": ("named",None,4,0),
    "green48-optin": ("green48",[48,True,False],4,0),
    "green48-optout": ("green48",[48,True,False],0,0),
    "green40-short": ("green40",[40,False,False],0,0),
    "green56-reserved": ("green56",[56,False,True],0,0),
    "current56-reserved": ("current", [56,False,True],0,0),
    "current96-reserved": ("current", [96,False,True],0,0),
    "current120-reserved": ("current", [120,False,True],0,0),
    "green48-fault": ("green48",[48,True,False],4,2),
}

def need(ok, msg):
    if not ok:
        raise ValueError(msg)

def git(*args):
    return subprocess.check_output(["git","--no-optional-locks","-C",str(SOURCE),*args],text=True).strip()

def read(p):
    return read_object(p.read_bytes())

def write(p,v):
    with p.open("x",encoding="utf-8") as f:
        json.dump(v,f,indent=2,sort_keys=True)
        f.write("\n")

def resources():
    status=ctypes.create_string_buffer(64)
    ctypes.c_ulong.from_buffer(status).value=64
    need(ctypes.windll.kernel32.GlobalMemoryStatusEx(status), "Cannot query physical RAM")
    ram=ctypes.c_ulong.from_buffer(status,4).value
    c,d=(shutil.disk_usage(x).free/2**30 for x in ("C:/","D:/"))
    need(c>=25 and d>=50 and ram<85,f"Resource guard: C={c:.2f} D={d:.2f} RAM={ram}")
    return {"C_GiB":c,"D_GiB":d,"RAM_pct":ram}

def case_run(root, name, exe, host, probe):
    product,offer,calls,faults=ARMS[name]
    stage=root/name
    pkg=stage/"plugins"/"conformance.damage"
    pkg.mkdir(parents=True)
    (stage/"configs").mkdir()
    (stage/"data").mkdir()
    (pkg/"FixturePlugin.dll").write_bytes(probe)
    write(pkg/"plugin.json",{"id":"conformance.damage","apiVersion":1,"entryAssembly":"FixturePlugin.dll","entryType":"DamageModifier"})
    env=dict(boot_environment(),SLFORGE_PUBLIC_API_FIXTURE=str(stage),SLRUSTED_TEST_DATA=str(PRACTICE),
             SLFORGE_NETHOST=str(OLD/"inputs/nethost.dll"),SLFORGE_GAMEPLAY_HOST=str(host),SLFORGE_BEFORE_DAMAGE_CASE=name)
    for flag in ("SLFORGE_PRIVATE_GENERATOR_COHORT", "SLFORGE_PRIVATE_FACILITY_COHORT",
                 "SLFORGE_PRIVATE_GREENFIELD_COMMANDS", "SLFORGE_PRIVATE_BEFORE_DAMAGE"):
        env.pop(flag, None)
    if name == "current96-reserved":
        env["SLFORGE_PRIVATE_GENERATOR_COHORT"] = "1"
    if name == "current120-reserved":
        env["SLFORGE_PRIVATE_FACILITY_COHORT"] = "1"
    args=[str(exe),CASE,"--exact","--ignored","--nocapture","--test-threads=1"]
    write(stage/"command.json",{"argv":args,"product":product,"host_sha256":sha(host),"case":name})
    with (stage/"stdout.log").open("xb") as out,(stage/"stderr.log").open("xb") as err, \
         (stage/"resources.jsonl").open("x",encoding="utf-8") as usage:
        resources()
        proc=subprocess.Popen(args,cwd=stage,env=env,stdout=out,stderr=err)
        end=time.monotonic()+120
        try:
            while proc.poll() is None:
                usage.write(json.dumps(resources())+"\n")
                usage.flush()
                need(time.monotonic()<end,f"{name}: 120s elapsed")
                time.sleep(.5)
        except BaseException:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=10)
            raise
    raw=(stage/"stdout.log").read_text(encoding="utf-8")
    errs=(stage/"stderr.log").read_text(encoding="utf-8")
    records=re.findall(r"SLFORGE_BEFORE_DAMAGE_OPTIN=(\{[^\r\n]+\})",raw)
    need(proc.returncode==0 and raw.count("test result: ok. 1 passed;")==1 and len(records)==1,f"{name}: no passing witness")
    row=json.loads(records[0])
    active=(name=="named" or name=="green48-optin")
    damage=5.0 if active else 10.0
    expected=[[damage,False]]+([[99.0,True]] if calls else [])+[[18.5 if active else 37.0,True],[-1.0,True]]
    need(row=={"case":name,"offer":offer,"decisions":expected,"greenfield_crossings":calls if name!="named" else 0,
               "injected_after_success":faults,"managed_calls":calls,"health_removed_before_stop":damage,
               "health_removed_after_stop":10.0,"native_after_stop":[10.0,False]},f"{name}: unexpected exact semantics")
    need((raw+"\n"+errs).count("SLForge greenfield BeforeDamage: invalid managed before-damage response")==faults,
         f"{name}: invalid-reply diagnostic/cardinality mismatch")
    if name!="named":
        need(raw.count("SLForge: started: 1 active, 0 refused.")==1 and raw.count("greenfield shutdown acknowledged")==1,
             f"{name}: installed roster or stop mismatch")
    return {"row":row,"argv":args,"exit":proc.returncode,"host_sha256":sha(host),
            "stdout_sha256":sha(stage/"stdout.log"),"stderr_sha256":sha(stage/"stderr.log")}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ("native-receipt","cargo-json","output"):
        parser.add_argument("--"+key,type=lambda s:Path(s).resolve())
    parser.add_argument("--current-product", type=lambda s:Path(s).resolve())
    parser.add_argument("--current-product-pins", type=lambda s:Path(s).resolve())
    parser.add_argument("--current-product-pins-sha")
    parser.add_argument("--execute",action="store_true")
    args=parser.parse_args()
    if not args.execute:
        print(json.dumps({"offline":True,"arms":ARMS},indent=2))
        return
    need(args.native_receipt and args.cargo_json and args.output,"Execution requires explicit native custody and new output")
    need(args.current_product and args.current_product_pins and
         args.current_product_pins_sha == sha(args.current_product_pins),
         "Exact current product and independently pinned product file map required")
    current_pins=read(args.current_product_pins)
    head=git("rev-parse","HEAD")
    need(not git("status","--porcelain") and git("merge-base",BASE,head)==BASE,"Expected clean 5750 test-probe leaf")
    nr=read(args.native_receipt)
    exe=Path(nr["test_bin"]).resolve()
    cargo=nr["compiler_artifact"]
    records=[json.loads(line) for line in args.cargo_json.read_text(encoding="utf-8-sig").splitlines() if line.startswith("{")]
    need(nr["head"]==head and nr["sha256"]==sha(exe) and nr["cargo_json_sha256"]==sha(args.cargo_json) and
         records.count(cargo)==1 and not cargo["fresh"] and Path(cargo["executable"]).resolve()==exe and
         Path(cargo["target"]["src_path"]).resolve().is_relative_to(SOURCE) and cargo["profile"]["test"] and
         "greenfield-game-interop" in cargo["features"],"Wrong exact test build")
    need(ARCHIVE_SHA==sha(ARCHIVE) and CURRENT_SHA==sha(CURRENT),"Input manifest changed")
    old,new=read(ARCHIVE),read(CURRENT)
    need(old["data"]==new["data"],"Different pinned gameplay data")
    nethost=OLD/"inputs/nethost.dll"
    probe=OLD/"inputs/FixturePlugin.dll"
    need(sha(probe)==FIXTURE_SHA,"FixturePlugin changed")
    hosts={
        "named":(D5/"managed/bin/SLForge.InProcess/release/SLForge.InProcess.dll","SLForge.InProcess.dll"),
        "green56":(D5/"managed/bin/SLForge.Host.Game/release/SLForge.Host.Game.dll","SLForge.Host.Game.dll"),
        "green48":(OLD/"inputs/green/SLForge.Host.Game.dll","SLForge.Host.Game.dll"),
        "current":(args.current_product/"SLForge.Host.Game.dll","SLForge.Host.Game.dll"),
        "green40":(OLD/"inputs/older-green/SLForge.Host.Game.dll","SLForge.Host.Game.dll"),
    }
    manifest={"version":1,"data":new["data"],"native":{"test_bin":nr["sha256"],"nethost":NETHOST_SHA},
              "managed":{"named":new["managed"]["named"],"green56":new["managed"]["green"],
                         "current":current_pins, "green48":old["managed"]["green"],"green40":old["managed"]["older-green"]}}
    verify_inputs(manifest,{"test_bin":exe,"nethost":nethost},hosts,PRACTICE,DATA_FILES)
    need(not any(args.output.is_relative_to(root) for root in
                 (SOURCE,OLD,D5,PRACTICE,args.current_product,args.current_product_pins.parent,exe.parent,args.cargo_json.parent)),"Output overlaps immutable inputs")
    args.output.mkdir()
    write(args.output/"input-manifest.json",manifest)
    rows={name:case_run(args.output,name,exe,hosts[details[0]][0],probe.read_bytes()) for name,details in ARMS.items()}
    for key in ("decisions","managed_calls","health_removed_before_stop","health_removed_after_stop","native_after_stop"):
        need(rows["named"]["row"][key]==rows["green48-optin"]["row"][key],"Paired Named/48 decision does not match")
    verify_inputs(manifest,{"test_bin":exe,"nethost":nethost},hosts,PRACTICE,DATA_FILES)
    need(sha(probe)==FIXTURE_SHA and git("rev-parse","HEAD")==head and not git("status","--porcelain"),"Inputs changed mid-witness")
    write(args.output/"summary.json",{"head":head,"source_base":BASE,"exit":0,"fixture_sha256":FIXTURE_SHA,
          "native":nr,"product_sources":{"green48":"f1d40b75614c155ade08c5c0f581c09054fd35f0",
             "green40":"f93adcc493e740c1fd828b40d0555644759f58d9",
             "named":"pinned d5","green56":"pinned d5","current_pins_sha256":args.current_product_pins_sha},
          "scope":"test-only Rust opt-in; production BeforeDamage remains disabled","cases":rows})
    print(f"PASS: {len(rows)} exact offline cases")

if __name__=="__main__":
    main()
