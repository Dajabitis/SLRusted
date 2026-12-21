"""Strict two-arm source-only #38 Named fixture runner; use only after a slot."""
import argparse
import hashlib
import json
import re
import runpy
import subprocess
import struct
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[2]
CASE = "slforge::tests::public_api::decontamination_named_fixture::installed_named_decontamination_phase_is_controller_commit"
DATA = ("schema/schema.json", "world/identities.json", "world/mapgen.json", "world/roles.json", "world/items.json")
PHASES = [("round-start-controller-still-disabled", []), ("late-enable-clock-only", []),
          ("equal-to-threshold-not-a-phase", []), ("first-actual-phase", [38]),
          ("disabled-clock-frozen-no-phase", []), ("resume-does-not-repeat-first", []),
          ("catchup-first-only", [38]), ("catchup-second-same-elapsed", [38]),
          ("catchup-exhausted-no-repeat", []), ("post-stop-actual-phase-native-only", [38])]


def need(value, message):
    if not value:
        raise ValueError(message)


def score(root, case):
    active = case in ("active", "green")
    text = (root / "stdout.log").read_text(encoding="utf-8-sig")
    trace = (root / "witness.log").read_text(encoding="utf-8-sig").splitlines()
    need("test result: ok. 1 passed;" in text and
         text.count(f"DECON_NAMED_INSTALLED case={case}") == 1, "wrong or skipped selector")
    phases, rows = [], []
    for line in text.splitlines():
        p = f"test {CASE} ... "
        if not phases and line.startswith(p + "DECON_NAMED_PHASE "):
            line = line.removeprefix(p)
        if line.startswith("DECON_NAMED_PHASE "):
            phases.append((line.removeprefix("DECON_NAMED_PHASE "), []))
        elif line.startswith("DECON_NAMED_NATIVE "):
            raw = line.removeprefix("DECON_NAMED_NATIVE ")
            need(phases, "native event before known phase")
            fields = raw.split(";")
            need(len(fields) == 3 and re.fullmatch(r"[0-9A-F]{8}", fields[2]), "wrong f32 bit payload")
            values = (int(fields[0]), int(fields[1]), fields[2])
            phases[-1][1].append(values[0])
            rows.append((raw, values))
    need(phases == PHASES and len(rows) == 4, "controller phase chronology changed")
    decoded = [v for _, v in rows]
    need([v[1] for v in decoded] == [0, 1, 2, 3] and decoded[1][2] == decoded[2][2],
         "skipped phase or fabricated elapsed in same-sample catch-up")
    first, catchup, _, stopped = [struct.unpack(">f", bytes.fromhex(v[2]))[0] for v in decoded]
    need(42.24 < first < 42.26 and 438.24 < catchup < 438.26 and 636.24 < stopped < 636.26,
         "unexpected elapsed sample")
    expected = ["enable"]
    if active:
        expected += [f"typed;{row}" for row, _ in rows[:3]]
    need(trace == expected + ["disable"], "wrong managed delivery or retirement")
    return {"native": [row for row, _ in rows], "typed": 3 if active else 0,
            "costs_checked_per_phase_by_native_fixture": 3 if active else 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("test-bin", "nethost", "data", "named-host", "fixture", "manifest", "output"):
        parser.add_argument("--"+key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--green-host", type=lambda s: Path(s).resolve())
    parser.add_argument("--old-green-host", type=lambda s: Path(s).resolve())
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
    if arg.old_green_host is not None:
        required.add("managed_old")
        need(arg.old_green_host.parent != (arg.green_host or arg.named_host).parent,
             "old provider must be a distinct closure")
    need(set(m) == required and m["version"] == 1
         and set(m["data"]) == set(DATA) and set(m["native"]) == {"test_bin", "nethost"},
         "wrong exact source/witness custody shape")
    head = subprocess.check_output(["git", "-C", str(SOURCE), "rev-parse", "HEAD"], timeout=10).decode().strip()
    need(re.fullmatch(r"[a-f0-9]{40}", m["head"]) and head == m["head"] and
         not subprocess.check_output(["git", "-C", str(SOURCE), "status", "--porcelain"], timeout=10).strip(),
         "dirty or mismatched Named source")
    need(arg.fixture.name == "DecontaminationNamedWitness.dll" and
         not any(arg.output.is_relative_to(p) for p in (SOURCE, arg.data, arg.named_host.parent, (arg.green_host or arg.named_host).parent,
                                                  (arg.old_green_host or arg.named_host).parent)),
         "unisolated or unexpected fixture/profile")
    def verify():
        verify_file(arg.test_bin, m["native"]["test_bin"])
        verify_file(arg.nethost, m["native"]["nethost"])
        verify_file(arg.fixture, m["fixture"])
        verify_managed(arg.named_host, "SLForge.InProcess.dll", m["managed"])
        if arg.green_host is not None:
            verify_managed(arg.green_host, "SLForge.Host.Game.dll", m["managed_green"])
        if arg.old_green_host is not None:
            verify_managed(arg.old_green_host, "SLForge.Host.Game.dll", m["managed_old"])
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
    if arg.old_green_host is not None:
        cases += ("old-requested",)
    for case in cases:
        root = arg.output / case
        (root / "plugins" / "witness.local.decontamination-phase").mkdir(parents=True)
        for folder in ("configs", "data", "tmp"):
            (root / folder).mkdir()
        package = root / "plugins" / "witness.local.decontamination-phase"
        dll = package / arg.fixture.name
        dll.write_bytes(arg.fixture.read_bytes())
        verify_file(dll, m["fixture"])
        manifest = HERE / ("plugin.json" if case not in ("idle", "green-idle") else "plugin-idle.json")
        (package / "plugin.json").write_bytes(manifest.read_bytes())
        env = dict(clean, SLRUSTED_STRICT_FIXTURES="1", SLRUSTED_TEST_DATA=str(arg.data),
                   SLFORGE_PUBLIC_API_FIXTURE=str(root), SLFORGE_NETHOST=str(arg.nethost),
                   SLFORGE_GAMEPLAY_HOST=str(arg.old_green_host if case == "old-requested" else (arg.green_host if case.startswith("green") else arg.named_host)), SLFORGE_DECON_NAMED_CASE=case,
                   SLFORGE_DECON_NAMED_LOG=str(root / "witness.log"))
        if case in ("green", "green-idle", "old-requested"):
            env["SLFORGE_PRIVATE_SESSION_OBSERVATIONS"] = "1"
        env.update({k:str(root / "tmp") for k in ("TEMP", "TMP", "TMPDIR")})
        selector = ("slforge::tests::public_api::session_observations_boot::old_session_observations_offer_is_refused"
                    if case == "old-requested" else CASE)
        cmd = [str(arg.test_bin), selector, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
        (root / "launch.json").write_text(json.dumps({"argv":cmd,"manifest_sha":hashlib.sha256(manifest.read_bytes()).hexdigest()}))
        code = guard(cmd, root, env)
        (root / "exit.json").write_text(json.dumps({"exit":code}))
        need(code == 0, case)
        if case == "old-requested":
            stdout = (root / "stdout.log").read_text(encoding="utf-8-sig")
            witness = (root / "witness.log").read_text(encoding="utf-8-sig").splitlines()
            need("test result: ok. 1 passed;" in stdout and
                 stdout.count("SESSION_OBSERVATIONS_OLD_REFUSED_AND_RETIRED") == 1 and
                 stdout.count("private Greenfield session observations requested but its full event prefix is unsupported") == 1 and
                 stdout.count("SLForge: greenfield shutdown acknowledged") == 1 and
                 witness == ["enable", "disable"], "old provider did not explicitly refuse and retire")
            report[case] = {"explicit_refusal": True, "owner_retired": True, "typed": 0}
        else:
            report[case] = score(root, case)
    verify()
    need(custody.read_bytes() == raw and arg.manifest.read_bytes() == raw, "manifest changed")
    (arg.output / "summary.json").write_text(json.dumps({"head":head,
        "manifest_sha256":hashlib.sha256(raw).hexdigest(),"input_rehash":True,"arms":report}, indent=2))


if __name__ == "__main__":
    main()
