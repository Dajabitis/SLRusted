"""Run one guarded, no-socket installed stock fictional custody proof after explicit slot approval."""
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

FLAG = "SLFORGE_PRIVATE_HANDCUFF_POST"
PLUGIN = "witness.local.handcuff-post"
DISABLED = "private Greenfield handcuff post cohort requested but its full event prefix is unsupported"
CASE = "slforge::tests::public_api::handcuff_post_boot::installed_stock_handcuff_post_cohort"
FILES = ("schema/schema.json", "world/identities.json", "world/items.json", "world/mapgen.json", "world/roles.json")
OPS = {"player_handcuffed": 6, "player_handcuffs_removed": 6}
PHASES = [("malformed-or-not-held", []), ("out-of-range", []),
          ("player-cuffed", [51]), ("rate-limited-and-duplicate", []), ("voluntary-release", [52]),
          ("cuffed-for-distance-lapse", [51]), ("custody-lapsed", [52]),
          ("cuffed-before-new-role", [51]), ("role-changed-current-incarnation", [52]),
          ("owner-left-before-drain", [51, 52]), ("admin-cuffed-actorless", [51]),
          ("admin-recuff-release-first", [52, 51]), ("admin-released", [52]),
          ("already-released", []), ("post-stop-cuffed", [51]), ("post-stop-released", [52])]


def need(value, message):
    if not value:
        raise ValueError(message)


def score(root, case):
    text = (root / "stdout.log").read_text(encoding="utf-8-sig")
    stderr = (root / "stderr.log").read_text(encoding="utf-8-sig")
    trace = (root / "witness.log").read_text(encoding="utf-8-sig").splitlines()
    need("test result: ok. 1 passed;" in text, "missing exact test result")
    native = []
    observed_phases = []
    for line in text.splitlines():
        prefix = f"test {CASE} ... "
        if not observed_phases and line.startswith(prefix + "HANDCUFF_POST_PHASE "):
            line = line.removeprefix(prefix)
        if line.startswith("HANDCUFF_POST_PHASE "):
            observed_phases.append((line.removeprefix("HANDCUFF_POST_PHASE "), []))
        elif line.startswith("HANDCUFF_POST_NATIVE "):
            raw = line.removeprefix("HANDCUFF_POST_NATIVE ")
            need(bool(observed_phases), "native fact before phase")
            values = list(map(int, raw.split(";")))
            observed_phases[-1][1].append(values[0])
            native.append(raw)
    if case == "old-requested":
        need((text + stderr).count(DISABLED) == 1 and text.count("HANDCUFF_POST_OLD_REFUSED_AND_RETIRED") == 1
             and not native and trace == ["enable", "disable"], "imprecise old refusal or leaked witness")
        return {"old_refusal": True, "native": [], "costs": {}}
    need(observed_phases == PHASES and f"HANDCUFF_POST_INSTALLED case={case}" in text, "missing native chronology")
    rows = [tuple(map(int, row.split(";"))) for row in native]
    need(len(rows) == 14 and all(len(r) == (9 if r[0] == 51 else 6) for r in rows), "malformed native row")
    first = rows[0][1:5]
    attacker = rows[0][5:9]
    changed = rows[5][1:5]
    current = rows[6][1:5]
    need(first[0] >= 0 and first[1] > 0 and first[3] > 0 and attacker[0] >= 0
         and attacker[0] != first[0] and attacker[1] > 0 and attacker[3] > 0, "positive actor identity")
    need(first[:3] == changed[:3] == current[:3] and len({first[3], changed[3], current[3]}) == 3,
         "role/identity transitions were not preserved")
    absent = (-1, 0, 0, 0)
    need(rows == [(51, *first, *attacker), (52, *first, 0),
                  (51, *first, *attacker), (52, *first, 1),
                  (51, *first, *attacker), (52, *changed, 2),
                  (51, *current, *absent), (52, *current, 3),
                  (51, *current, *absent), (52, *current, 4), (51, *current, *absent),
                  (52, *current, 4), (51, *current, *absent), (52, *current, 4)],
         "cause, optional attacker or owner FIFO mismatch")
    costs = re.findall(r"^HANDCUFF_POST_COSTS (\{[^{}\r\n]*\})$", text, re.M)
    need(len(costs) == 1, "expected exactly one final cost receipt")
    active = case in ("named", "green")
    actual_costs = json.loads(costs[0])
    need(actual_costs == (OPS if active else {}), f"wrong costs {actual_costs}")
    expected = ["enable"]
    if active:
        expected += [f"{stage};{row}" for row in native[:-2] for stage in ("typed", "virtual")]
    need(trace == expected + ["disable"], "wrong callbacks, retirement, or zero-interest case")
    return {"native": native, "costs": actual_costs, "typed": 12 if active else 0}


def guarded_run(argv, root, env):
    import psutil
    with (root / "stdout.log").open("xb") as stdout, (root / "stderr.log").open("xb") as stderr, \
         (root / "resources.csv").open("x", encoding="utf-8", newline="") as q:
        w = csv.writer(q)
        w.writerow(["time", "system_free_GiB", "evidence_free_GiB", "RAM_percent", "owned_pid"])
        def guard(pid):
            disks = ("C:/", "D:/") if os.name == "nt" else ("/", root)
            c, d = (shutil.disk_usage(x).free / 2**30 for x in disks)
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
    need(not subprocess.check_output(["git", "-C", str(checkout), "status", "--porcelain"], timeout=10).strip(),
         "scorer/worktree is dirty")
    need(set(m["native"]) == {"test_bin", "nethost"} and set(m["managed"]) == {"named", "green", "old"}
         and set(m["data"]) == set(FILES), "incomplete custody profile")
    hosts = {"named":args.named_host, "green":args.green_host, "old":args.old_host}
    here = Path(__file__).resolve().parent
    need(args.fixture.name == "HandcuffPostWitness.dll", "wrong witness DLL")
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
                   SLFORGE_NETHOST=str(args.nethost), SLFORGE_HANDCUFF_POST_CASE=case,
                   SLFORGE_HANDCUFF_POST_LOG=str(root / "witness.log"))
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
