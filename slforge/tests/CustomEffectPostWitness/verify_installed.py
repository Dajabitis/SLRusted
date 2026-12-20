"""Run one guarded, no-socket installed custom effect post proof after explicit slot approval."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "greenfield/tests"))
from boot_provenance import boot_environment, read_object, verify_file, verify_managed_product

FLAG = "SLFORGE_PRIVATE_CUSTOM_EFFECT_POST"
PLUGIN = "witness.local.custom-effect-post"
DISABLED = "private Greenfield custom effect post cohort requested but its full event prefix is unsupported"
CASE = "slforge::tests::public_api::custom_effect_post_boot::installed_custom_effect_post_uses_committed_native_instances"
FILES = ("schema/schema.json", "world/identities.json", "world/items.json", "world/mapgen.json", "world/roles.json")
EXPECTED = ["manual-apply", "manual-remove", "timed-apply", "expire", "after-stop-apply", "after-stop-remove"]

def need(value, message):
    if not value:
        raise ValueError(message)


def score(root, case):
    text = (root / "stdout.log").read_text(encoding="utf-8-sig")
    stderr = (root / "stderr.log").read_text(encoding="utf-8-sig")
    trace = (root / "witness.log").read_text(encoding="utf-8-sig").splitlines()
    need("test result: ok. 1 passed;" in text, "missing exact test result")
    prefix = f"\ntest {CASE} ... CUSTOM_EFFECT_POST_NATIVE "
    text = text.replace(prefix, "\nCUSTOM_EFFECT_POST_NATIVE ", 1)
    native = re.findall(r"^CUSTOM_EFFECT_POST_NATIVE ([^;]+);([^\r\n]+)$", text, re.M)
    if case == "old-requested":
        need((text+stderr).count(DISABLED) == 1 and text.count("CUSTOM_EFFECT_POST_OLD_REFUSED_AND_RETIRED") == 1
             and not native and trace == ["enable", "disable"], "imprecise old refusal or leaked witness")
        return {"old_refusal": True, "native": [], "costs": 0}
    need([label for label, _ in native] == EXPECTED and f"CUSTOM_EFFECT_POST_INSTALLED case={case}" in text,
         "missing native chronology")
    identities, generations = [], []
    for (label, row), tail in zip(native, [(2.,5.),(0,),(3.,1.),(1,),(2.,5.),(0,)]):
        fields = row.split(";")
        is_applied = label.endswith("-apply")
        need(len(fields)==7+len(tail) and fields[0]==("75" if is_applied else "76"), "wrong row shape")
        actor = tuple(map(int,fields[1:5]))
        generation = int(fields[6])
        need(actor[0]>0 and actor[1]>0 and actor[3]>0 and generation>0 and fields[5]=="fixture.effect.薬"
             and tuple(map(float,fields[7:]))==tail,"wrong native identity/UTF8/cause")
        identities.append(actor);generations.append(generation)
    need(len(set(identities))==1 and generations[::2]==generations[1::2]
         and len(set(generations))==3,"actor or generation mismatch")
    active = case in ("named", "green")
    calls = re.findall(r"^CUSTOM_EFFECT_POST_COSTS (\d+)$", text, re.M)
    need(calls == (["4"] if active else ["0"]), "wrong scoped cost count")
    wanted = ["enable"]
    if active:
        wanted += [f"{stage};{row}" for _, row in native[:-2] for stage in ("typed", "virtual")]
    need(trace == wanted + ["disable"], "wrong callbacks, retirement, or zero-interest case")
    return {"native": native, "costs": int(calls[0])}


def guarded_run(argv, root, env):
    import psutil
    with (root / "stdout.log").open("xb") as stdout, (root / "stderr.log").open("xb") as stderr, \
         (root / "resources.csv").open("x", encoding="utf-8", newline="") as q:
        w = csv.writer(q)
        w.writerow(["time", "C_GiB", "D_GiB", "RAM_percent", "owned_pid"])
        def guard(pid):
            c, d = (shutil.disk_usage(x).free / 2**30 for x in ("C:/", "D:/"))
            ram = psutil.virtual_memory().percent
            w.writerow([time.time(), c, d, ram, pid])
            q.flush()
            need(c >= 25 and d >= 50 and ram <= 90, f"physical guard C={c} D={d} RAM={ram}")
        guard("")
        run = subprocess.Popen(argv, cwd=root, env=env, stdout=stdout, stderr=stderr)
        try:
            end = time.monotonic() + 120
            while run.poll() is None:
                guard(run.pid)
                need(time.monotonic() < end, "one-process installed fixture exceeded 120 s")
                time.sleep(.25)
        finally:
            if run.poll() is None:
                run.kill()
                run.wait(8)
        return run.returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("test-bin", "nethost", "data", "named-host", "green-host", "old-host",
                "fixture", "manifest", "output"):
        parser.add_argument("--"+key, type=lambda s: Path(s).resolve(), required=True)
    args = parser.parse_args()
    m = read_object(args.manifest.read_bytes())
    need(set(m) == {"version", "head", "old_head", "native", "managed", "data", "fixture"} and m["version"] == 1,
         "wrong v1 custody manifest")
    need(m["head"] != m["old_head"] and all(re.fullmatch(r"[a-f0-9]{40}", m[k]) for k in ("head", "old_head")),
         "expected exact independent source commits")
    checkout = Path(__file__).resolve().parents[3]
    commit = subprocess.check_output(["git", "-C", str(checkout), "rev-parse", "HEAD"], timeout=10).decode().strip()
    need(commit == m["head"], "scorer/worktree does not match exact new source")
    need(set(m["native"]) == {"test_bin", "nethost"} and set(m["managed"]) == {"named", "green", "old"}
         and set(m["data"]) == set(FILES), "incomplete custody profile")
    hosts = {"named":args.named_host, "green":args.green_host, "old":args.old_host}
    here = Path(__file__).resolve().parent
    need(args.fixture.name == "CustomEffectPostWitness.dll", "wrong witness DLL")
    need(not any(args.output.is_relative_to(p) for p in (args.data, checkout, *(h.parent for h in hosts.values()))),
         "output must be independent of pins and source")
    def verify():
        verify_file(args.test_bin, m["native"]["test_bin"])
        verify_file(args.nethost, m["native"]["nethost"])
        verify_file(args.fixture, m["fixture"])
        for profile, host in hosts.items():
            entry = "SLForge.InProcess.dll" if profile == "named" else "SLForge.Host.Game.dll"
            verify_managed_product(host, entry, m["managed"][profile])
        for name, pin in m["data"].items():
            f = args.data / name
            need(f.resolve(strict=True).is_relative_to(args.data), "data path escaped")
            verify_file(f, pin)
    verify()
    clean = {k:v for k,v in boot_environment().items()
             if not k.upper().startswith(("SLFORGE_", "SLRUSTED_", "SLBOT_"))}
    args.output.mkdir()
    custody = args.output / "input-manifest.json"
    custody.write_bytes(args.manifest.read_bytes())
    result = {}
    for case, profile, opted in [("named","named",False), ("green","green",True),
        ("green-idle","green",True), ("green-off","green",False), ("old-off","old",False),
        ("old-requested","old",True)]:
        root = args.output / case
        root.mkdir()
        for folder in ("plugins", "configs", "data", "tmp"):
            (root / folder).mkdir()
        package = root / "plugins" / PLUGIN
        package.mkdir()
        package.joinpath(args.fixture.name).write_bytes(args.fixture.read_bytes())
        doc = here / ("plugin-idle.json" if case == "green-idle" else "plugin.json")
        package.joinpath("plugin.json").write_bytes(doc.read_bytes())
        verify_file(package / args.fixture.name, m["fixture"])
        env = dict(clean, SLFORGE_PUBLIC_API_FIXTURE=str(root), SLRUSTED_STRICT_FIXTURES="1",
                   SLRUSTED_TEST_DATA=str(args.data), SLFORGE_GAMEPLAY_HOST=str(hosts[profile]),
                   SLFORGE_NETHOST=str(args.nethost), SLFORGE_CUSTOM_EFFECT_POST_CASE=case,
                   SLFORGE_CUSTOM_EFFECT_POST_LOG=str(root / "witness.log"))
        env.update({key:str(root / "tmp") for key in ("TEMP", "TMP", "TMPDIR")})
        if opted:
            env[FLAG] = "1"
        argv = [str(args.test_bin), CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
        (root / "launch.json").write_text(json.dumps({"argv": argv, "profile": profile, "flag": opted}, indent=2))
        exit_code = guarded_run(argv, root, env)
        (root / "exit.json").write_text(json.dumps({"exit": exit_code}))
        need(exit_code == 0, f"{case}: inspect raw logs")
        result[case] = score(root, case)
    verify()
    (args.output / "summary.json").write_text(json.dumps({"source":commit, "old_head":m["old_head"],
        "manifest_sha256":hashlib.sha256(custody.read_bytes()).hexdigest(), "input_rehash":True,
        "arms":result}, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
