"""Offline receipt scorer. This script never launches a process."""
import argparse
import json
import re
from pathlib import Path

PHASES = [("apply",25),("intensity-change",35),("active-clear",0),("timed-apply",12),("expiry",0),("retired-native-only",10)]
SILENT = ["unknown","same-intensity-refresh","old-deadline","already-clear","before-expiry","after-expiry-redrain"]
SELECTOR = "slforge::tests::public_api::stock_effect_named_boot::installed_stock_effect_changed_named_control"

def score(text, witness, code, active):
    if code != 0 or "test result: ok. 1 passed;" not in text:
        raise ValueError("exact installed selector failed")
    text = text.replace(f"\ntest {SELECTOR} ... STOCK_EFFECT_", "\nSTOCK_EFFECT_", 1)
    phases = re.findall(r"^STOCK_EFFECT_NATIVE ([^;]+);([^ \r\n]+)$", text, re.M)
    if [phase for phase, _ in phases] != [p for p, _ in PHASES] or re.findall(r"^STOCK_EFFECT_SILENT ([^\r\n]+)$", text, re.M) != SILENT:
        raise ValueError("missing or reordered native phases")
    identity = None
    for (_, row), (_, intensity) in zip(phases, PHASES):
        conn,net,player,epoch,name,raw,enabled = row.split(";")
        actor = tuple(map(int,(conn,net,player,epoch)))
        if min(actor[0],actor[1],actor[3])<=0 or (identity is not None and actor!=identity):
            raise ValueError("wrong actor identity")
        identity = actor
        if name != "MovementBoost" or (int(raw),int(enabled)) != (intensity,int(intensity>0)):
            raise ValueError("wrong committed payload")
    expected = ["enable"]
    if active:
        expected += [f"{kind};{row}" for _,row in phases[:-1] for kind in ("typed","virtual")]
    expected += ["disable"]
    if witness.splitlines()!=expected or re.findall(r"^STOCK_EFFECT_COSTS (\d+)$",text,re.M)!=["5" if active else "0"]:
        raise ValueError("wrong callback order, removal, or scoped costs")
    return {"facts":phases,"silent":SILENT,"managed_calls":5 if active else 0}

if __name__=="__main__":
    a=argparse.ArgumentParser(description=__doc__)
    for key in ("stdout","witness","exit"):
        a.add_argument("--"+key,type=Path,required=True)
    a.add_argument("--expected",choices=("active","silent","old-requested"),required=True)
    a.add_argument("--case",choices=("named","green","idle","off","old-off","old-requested"),required=True)
    a.add_argument("--stderr",type=Path)
    p=a.parse_args()
    rd=lambda f:f.read_text(encoding="utf-8-sig")
    raw, witness, code = rd(p.stdout), rd(p.witness), int(rd(p.exit))
    required_mode = "active" if p.case in {"named","green"} else ("old-requested" if p.case=="old-requested" else "silent")
    if p.expected != required_mode:
        raise SystemExit("arm and expectation mismatch")
    if p.case == "old-requested":
        text = raw + ("\n" + rd(p.stderr) if p.stderr else "")
        if code != 0 or "test result: ok. 1 passed;" not in raw or witness.splitlines() != ["enable","disable"] \
                or text.count("STOCK_EFFECT_OLD_REFUSED_AND_RETIRED") != 1 \
                or "private Greenfield stock effect state requested but its full event prefix is unsupported" not in text \
                or "STOCK_EFFECT_NATIVE" in raw:
            raise SystemExit("old provider was not precisely rejected and retired")
        result = {"old_requested_refused":True,"managed_calls":0}
    else:
        if re.findall(r"^STOCK_EFFECT_PASS case=(.+)$",raw,re.M) != [p.case]:
            raise SystemExit("wrong installed arm")
        result = score(raw,witness,code,p.expected=="active")
    print(json.dumps(result,indent=2))
