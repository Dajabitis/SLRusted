"""Run one guarded, no-socket installed item-completion proof after explicit slot approval."""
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

FLAG = "SLFORGE_PRIVATE_ITEM_USE_COMPLETED"
PLUGIN = "witness.local.item-completed"
DISABLED = "private Greenfield item use completed requested but its full event prefix is unsupported"
CASE = "slforge::tests::public_api::item_use_completed_boot::installed_item_completion_preserves_owned_snapshots"
FILES = ("schema/schema.json", "world/identities.json", "world/items.json", "world/mapgen.json", "world/roles.json")
EXPECTED = ["stock", "unicode", "empty", "post-stop"]
CUSTOM_ID = "fixture.item-completed.medkit".encode().hex().upper()
UNICODE = "ПЂ\0и–¬".encode().hex().upper()


def need(value, message):
    if not value:
        raise ValueError(message)


def score(root, case):
    text = (root / "stdout.log").read_text(encoding="utf-8-sig")
    trace = (root / "witness.log").read_text(encoding="utf-8-sig").splitlines()
    need("test result: ok. 1 passed;" in text, "missing exact test result")
    # libtest may place the first native marker on its single exact test header.
    prefix = f"\ntest {CASE} ... ITEM_COMPLETED_NATIVE "
    text = text.replace(prefix, "\nITEM_COMPLETED_NATIVE ", 1)
    native = re.findall(r"^ITEM_COMPLETED_NATIVE ([^;]+);([^\r\n]+)$", text, re.M)
    if case == "old-requested":
        need(text.count(DISABLED) == 1 and text.count("ITEM_COMPLETED_OLD_REFUSED_AND_RETIRED") == 1
             and not native and trace == ["enable", "disable"], "imprecise old refusal or leaked witness")
        return {"old_refusal": True, "native": [], "costs": 0}
    need([label for label, _ in native] == EXPECTED and f"ITEM_COMPLETED_INSTALLED case={case}" in text,
         "missing native chronology")
    identities = []
    for label, row in native:
        fields = row.split(";")
        need(len(fields) == 10, "bad copied fields")
        conn, net, ra, incarnation, serial, kind, generation, type_generation = map(int, fields[:8])
        need(conn > 0 and net > 0 and incarnation > 0 and serial > 0 and kind == 14, "bad native actor or item")
        identities.append((conn, net, ra, incarnation))
        if label in ("stock", "post-stop"):
            need(generation == type_generation == 0 and fields[8:] == ["-", "-"], "vanilla metadata not null")
        else:
            need(generation > 0 and type_generation > 0 and fields[8] == CUSTOM_ID
                 and fields[9] == (UNICODE if label == "unicode" else ""), "custom snapshot lost bytes or generations")
    need(len(set(identities)) == 1, "same actor changed during one trajectory")
    unicode_row, empty_row = (native[i][1].split(";") for i in [1, 2])
    need(unicode_row[6] != empty_row[6] and unicode_row[7] == empty_row[7],
         "custom item reused instance generation or changed definition")
    active = case in ("named", "green")
    calls = re.findall(r"^ITEM_COMPLETED_COSTS (\d+)$", text, re.M)
    need(calls == (["3"] if active else ["0"]), "wrong scoped cost count")
    wanted = ["enable"]
    if active:
        wanted += [f"{stage};{row}" for _, row in native[:-1] for stage in ("typed", "virtual")]
        wanted += [f"retained;{row}" for _, row in native[:-1]]
    need(trace == wanted + ["disable"], "wrong callbacks, retained snapshot, or zero-interest case")
    return {"native": native, "costs": int(calls[0]), "retained": 3 if active else 0}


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
    need(args.fixture.name == "ItemUseCompletedWitness.dll", "wrong witness DLL")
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
                   SLFORGE_NETHOST=str(args.nethost), SLFORGE_ITEM_COMPLETED_CASE=case,
                   SLFORGE_ITEM_COMPLETED_LOG=str(root / "witness.log"))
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
