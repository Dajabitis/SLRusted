"""Strict two-arm source-only #37 Named fixture runner; use only after a slot."""
import argparse
import hashlib
import json
import re
import runpy
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[2]
CASE = "slforge::tests::public_api::tesla_shocked_named_fixture::installed_named_tesla_is_windup_not_damage"
DATA = ("schema/schema.json", "world/identities.json", "world/mapgen.json", "world/roles.json", "world/items.json")
PHASES = [("idle-radius-is-not-a-trigger", []), ("start-windup-no-fact", []),
          ("captured-actor-left-before-expiry", []), ("completed-stock-windup-original-actor", [37]),
          ("cold-gate-no-repeat", []), ("second-windup-no-fact", []),
          ("captured-actor-disconnected", []), ("after-departed-cooldown", []),
          ("post-stop-windup-no-fact", []), ("post-stop-actual-native-windup", [37])]


def need(value, message):
    if not value:
        raise ValueError(message)


def score(root, case):
    active = case in ("active", "green")
    text = (root / "stdout.log").read_text(encoding="utf-8-sig")
    trace = (root / "witness.log").read_text(encoding="utf-8-sig").splitlines()
    need("test result: ok. 1 passed;" in text and
         text.count(f"TESLA_NAMED_INSTALLED case={case}") == 1, "wrong or skipped selector")
    phases, rows = [], []
    for line in text.splitlines():
        p = f"test {CASE} ... "
        if not phases and line.startswith(p + "TESLA_NAMED_PHASE "):
            line = line.removeprefix(p)
        if line.startswith("TESLA_NAMED_PHASE "):
            phases.append((line.removeprefix("TESLA_NAMED_PHASE "), []))
        elif line.startswith("TESLA_NAMED_NATIVE "):
            raw = line.removeprefix("TESLA_NAMED_NATIVE ")
            need(phases, "native event before known phase")
            values = tuple(map(int, raw.split(";")))
            need(len(values) == 6, "unexpected event shape")
            phases[-1][1].append(values[0])
            rows.append((raw, values))
    need(phases == PHASES and len(rows) == 2, "Tesla windup chronology changed")
    first, stopped = [v for _, v in rows]
    need(first[5] == stopped[5] and first[5] > 0 and first[1] != stopped[1] and first[2] != stopped[2]
         and all(r[1] >= 0 and r[2] > 0 and r[4] > 0 for r in (first, stopped)),
         "unexpected captured actor, gate or post-stop fact")
    expected = ["enable"]
    if active:
        expected += [f"typed;{rows[0][0]}"]
    need(trace == expected + ["disable"], "wrong managed delivery or retirement")
    return {"native": [row for row, _ in rows], "typed": 1 if active else 0,
            "costs_checked_per_phase_by_native_fixture": 1 if active else 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("test-bin", "nethost", "data", "named-host", "fixture", "manifest", "output"):
        parser.add_argument("--"+key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--green-host", type=lambda s: Path(s).resolve())
    arg = parser.parse_args()
    helper = runpy.run_path(str(HERE.parent / "IntercomPostWitness/verify_installed.py"))
    verify_file = helper["verify_file"]
    verify_managed = helper["verify_managed_product"]
    guard = helper["guarded_run"]
    clean = {k:v for k,v in helper["boot_environment"]().items()
             if not k.upper().startswith(("SLFORGE_", "SLRUSTED_", "SLBOT_"))}
    raw = arg.manifest.read_bytes()
    m = helper["read_object"](raw)
    required = {"version", "head", "native", "managed", "data", "fixture"}
    if arg.green_host is not None:
        required.add("managed_green")
    need(set(m) == required and m["version"] == 1
         and set(m["data"]) == set(DATA) and set(m["native"]) == {"test_bin", "nethost"},
         "wrong exact source/witness custody shape")
    head = subprocess.check_output(["git", "-C", str(SOURCE), "rev-parse", "HEAD"], timeout=10).decode().strip()
    need(re.fullmatch(r"[a-f0-9]{40}", m["head"]) and head == m["head"] and
         not subprocess.check_output(["git", "-C", str(SOURCE), "status", "--porcelain"], timeout=10).strip(),
         "dirty or mismatched Named source")
    need(arg.fixture.name == "TeslaShockedNamedWitness.dll" and
         not any(arg.output.is_relative_to(p) for p in (SOURCE, arg.data, arg.named_host.parent, (arg.green_host or arg.named_host).parent)),
         "unisolated or unexpected fixture/profile")
    def verify():
        verify_file(arg.test_bin, m["native"]["test_bin"])
        verify_file(arg.nethost, m["native"]["nethost"])
        verify_file(arg.fixture, m["fixture"])
        verify_managed(arg.named_host, "SLForge.InProcess.dll", m["managed"])
        if arg.green_host is not None:
            verify_managed(arg.green_host, "SLForge.Host.Game.dll", m["managed_green"])
        for rel, sha in m["data"].items():
            f = arg.data / rel
            need(f.resolve(strict=True).is_relative_to(arg.data), "data escaped pin root")
            verify_file(f, sha)
    verify()
    arg.output.mkdir()
    custody = arg.output / "input-manifest.json"
    custody.write_bytes(raw)
    report = {}
    cases = ("active", "idle")
    if arg.green_host is not None:
        cases += ("green", "green-idle", "green-off")
    for case in cases:
        root = arg.output / case
        (root / "plugins" / "witness.local.tesla-shocked").mkdir(parents=True)
        for folder in ("configs", "data", "tmp"):
            (root / folder).mkdir()
        package = root / "plugins" / "witness.local.tesla-shocked"
        dll = package / arg.fixture.name
        dll.write_bytes(arg.fixture.read_bytes())
        verify_file(dll, m["fixture"])
        manifest = HERE / ("plugin.json" if case not in ("idle", "green-idle") else "plugin-idle.json")
        (package / "plugin.json").write_bytes(manifest.read_bytes())
        env = dict(clean, SLRUSTED_STRICT_FIXTURES="1", SLRUSTED_TEST_DATA=str(arg.data),
                   SLFORGE_PUBLIC_API_FIXTURE=str(root), SLFORGE_NETHOST=str(arg.nethost),
                   SLFORGE_GAMEPLAY_HOST=str(arg.green_host if case.startswith("green") else arg.named_host), SLFORGE_TESLA_NAMED_CASE=case,
                   SLFORGE_TESLA_NAMED_LOG=str(root / "witness.log"))
        if case in ("green", "green-idle"):
            env["SLFORGE_PRIVATE_SESSION_OBSERVATIONS"] = "1"
        env.update({k:str(root / "tmp") for k in ("TEMP", "TMP", "TMPDIR")})
        cmd = [str(arg.test_bin), CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
        (root / "launch.json").write_text(json.dumps({"argv":cmd,"manifest_sha":hashlib.sha256(manifest.read_bytes()).hexdigest()}))
        code = guard(cmd, root, env)
        (root / "exit.json").write_text(json.dumps({"exit":code}))
        need(code == 0, case)
        report[case] = score(root, case)
    verify()
    need(custody.read_bytes() == raw and arg.manifest.read_bytes() == raw, "manifest changed")
    (arg.output / "summary.json").write_text(json.dumps({"head":head,
        "manifest_sha256":hashlib.sha256(raw).hexdigest(),"input_rehash":True,"arms":report}, indent=2))


if __name__ == "__main__":
    main()
