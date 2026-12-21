"""Score offline current-contract BeforeDamage opt-in arms; no production route change."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

from boot_provenance import boot_environment, read_object, verify_inputs

CASE = ("slforge::tests::public_api::before_damage_optin::"
        "before_damage_optin_rejects_bad_managed_proposal_atomically")
DATA_FILES = {"schema/schema.json", "world/identities.json", "world/mapgen.json",
              "world/roles.json", "world/items.json"}
NAME = "conformance.damage"
IDLE = "facade-000"
# case: (profile, offer, entryType, managed_calls, faults, plugin_id, private flags)
ARMS = {
    "named": ("named", None, "DamageModifier", 4, 0, NAME, {}),
    "current56-reserved": ("green", [56, False, True], "DamageModifier", 0, 0, NAME, {}),
    "current96-reserved": ("green", [96, False, True], "DamageModifier", 0, 0, NAME,
                           {"SLFORGE_PRIVATE_GENERATOR_COHORT": "1"}),
    "current120-reserved": ("green", [120, False, True], "DamageModifier", 0, 0, NAME,
                            {"SLFORGE_PRIVATE_FACILITY_COHORT": "1"}),
    "current56-active": ("green", [56, True, True], "DamageModifier", 4, 0, NAME,
                         {"SLFORGE_PRIVATE_BEFORE_DAMAGE": "1"}),
    "current96-active": ("green", [96, True, True], "DamageModifier", 4, 0, NAME,
                         {"SLFORGE_PRIVATE_GENERATOR_COHORT": "1", "SLFORGE_PRIVATE_BEFORE_DAMAGE": "1"}),
    "current120-active": ("green", [120, True, True], "DamageModifier", 4, 0, NAME,
                          {"SLFORGE_PRIVATE_FACILITY_COHORT": "1", "SLFORGE_PRIVATE_BEFORE_DAMAGE": "1"}),
    "current144-active": ("green", [144, True, True], "DamageModifier", 4, 0, NAME,
                          {"SLFORGE_PRIVATE_ROUND_COHORT": "1", "SLFORGE_PRIVATE_BEFORE_DAMAGE": "1"}),
    "current56-fault": ("green", [56, True, True], "DamageModifier", 4, 2, NAME,
                        {"SLFORGE_PRIVATE_BEFORE_DAMAGE": "1"}),
    "current56-idle": ("green", [56, True, True], "DamageCostProbe", 0, 0, IDLE,
                       {"SLFORGE_PRIVATE_BEFORE_DAMAGE": "1"}),
}


def need(value, message):
    if not value:
        raise ValueError(message)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def resources():
    import psutil
    c, d = (shutil.disk_usage(x).free / 2**30 for x in ("C:/", "D:/"))
    ram = psutil.virtual_memory().percent
    need(c >= 25 and d >= 50 and ram <= 90, f"Resource guard: C={c:.2f} D={d:.2f} RAM={ram}")
    return {"C_GiB": c, "D_GiB": d, "RAM_pct": ram}


def run_arm(root, name, exe, host, nethost, data, probe):
    profile, offer, entry, calls, faults, plugin_id, flags = ARMS[name]
    stage = root / name
    pkg = stage / "plugins" / plugin_id
    pkg.mkdir(parents=True)
    for folder in ("configs", "data"):
        (stage / folder).mkdir()
    (pkg / "FixturePlugin.dll").write_bytes(probe)
    manifest = {"id": plugin_id, "apiVersion": 2, "entryAssembly": "FixturePlugin.dll",
                "entryType": entry}
    (pkg / "plugin.json").write_text(json.dumps(manifest), encoding="utf-8")
    env = dict(boot_environment(), SLFORGE_PUBLIC_API_FIXTURE=str(stage),
               SLRUSTED_TEST_DATA=str(data), SLFORGE_NETHOST=str(nethost),
               SLFORGE_GAMEPLAY_HOST=str(host), SLFORGE_BEFORE_DAMAGE_CASE=name)
    for flag in ("SLFORGE_PRIVATE_GENERATOR_COHORT", "SLFORGE_PRIVATE_FACILITY_COHORT",
                 "SLFORGE_PRIVATE_GREENFIELD_COMMANDS", "SLFORGE_PRIVATE_BEFORE_DAMAGE",
                 "SLFORGE_PRIVATE_ROUND_COHORT"):
        env.pop(flag, None)
    env.update(flags)
    argv = [str(exe), CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
    (stage / "command.json").write_text(json.dumps(
        {"argv": argv, "profile": profile, "host_sha256": sha(host), "case": name}, indent=2),
        encoding="utf-8")
    with (stage / "stdout.log").open("xb") as out, (stage / "stderr.log").open("xb") as err, \
         (stage / "resources.jsonl").open("x", encoding="utf-8") as usage:
        resources()
        proc = subprocess.Popen(argv, cwd=stage, env=env, stdout=out, stderr=err)
        end = time.monotonic() + 120
        try:
            while proc.poll() is None:
                usage.write(json.dumps(resources()) + "\n")
                usage.flush()
                need(time.monotonic() < end, f"{name}: 120s elapsed")
                time.sleep(.5)
        except BaseException:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=10)
            raise
    raw = (stage / "stdout.log").read_text(encoding="utf-8")
    errs = (stage / "stderr.log").read_text(encoding="utf-8")
    records = re.findall(r"SLFORGE_BEFORE_DAMAGE_OPTIN=(\{[^\r\n]+\})", raw)
    need(proc.returncode == 0 and raw.count("test result: ok. 1 passed;") == 1 and len(records) == 1,
         f"{name}: no passing witness")
    row = json.loads(records[0])
    active = name == "named" or (calls > 0 and faults == 0)
    eligible = calls > 0
    damage = 5.0 if active else 10.0
    expected = [[damage, False]]
    if eligible:
        expected.append([99.0, True])
    expected.append([18.5 if active else 37.0, True])
    expected.append([-1.0, True])
    reserved = ("current56-reserved", "current96-reserved", "current120-reserved")
    crossings = 0 if profile == "named" or name in reserved else len(expected)
    need(row == {"case": name, "offer": offer, "decisions": expected,
                 "greenfield_crossings": crossings, "injected_after_success": faults,
                 "managed_calls": calls, "health_removed_before_stop": damage,
                 "health_removed_after_stop": 10.0, "native_after_stop": [10.0, False]},
         f"{name}: unexpected exact semantics")
    need((raw + "\n" + errs).count("SLForge greenfield BeforeDamage: invalid managed before-damage response") == faults,
         f"{name}: invalid-reply diagnostic/cardinality mismatch")
    if profile != "named":
        need(raw.count("SLForge: started: 1 active, 0 refused.") == 1 and
             raw.count("greenfield shutdown acknowledged") == 1,
             f"{name}: installed roster or stop mismatch")
    return {"row": row, "argv": argv, "exit": proc.returncode, "host_sha256": sha(host),
            "stdout_sha256": sha(stage / "stdout.log"), "stderr_sha256": sha(stage / "stderr.log")}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("test-bin", "nethost", "data", "named-host", "green-host", "fixture",
                "manifest", "output"):
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--fixture-sha256", required=True,
                        help="hash of the one FixturePlugin build used for every arm")
    args = parser.parse_args()
    hosts = {"named": (args.named_host, "SLForge.InProcess.dll"),
             "green": (args.green_host, "SLForge.Host.Game.dll")}
    native = {"test_bin": args.test_bin, "nethost": args.nethost}
    manifest = read_object(args.manifest.read_bytes())
    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    probe = args.fixture.read_bytes()
    probe_sha = hashlib.sha256(probe).hexdigest()
    need(args.fixture.name == "FixturePlugin.dll" and probe_sha == args.fixture_sha256.lower(),
         "expected the SHA-pinned FixturePlugin.dll")
    need(not any(args.output.is_relative_to(root) for root in
                 (args.data, args.fixture.parent, args.test_bin.parent,
                  args.named_host.parent, args.green_host.parent)),
         "Output overlaps immutable inputs")
    args.output.mkdir()
    rows = {name: run_arm(args.output, name, args.test_bin, hosts[profile][0],
                          args.nethost, args.data, probe)
            for name, (profile, *_rest) in ARMS.items()}
    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    need(hashlib.sha256(args.fixture.read_bytes()).hexdigest() == probe_sha,
         "FixturePlugin changed mid-witness")
    result = {"version": 1, "fixture_sha256": probe_sha,
              "input_manifest_sha256": hashlib.sha256(args.manifest.read_bytes()).hexdigest(),
              "cases": rows}
    (args.output / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(f"PASS: {len(rows)} exact offline current-contract cases")


if __name__ == "__main__":
    main()
