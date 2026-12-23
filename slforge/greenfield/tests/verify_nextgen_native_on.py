"""Score Q-05: native ON BeforeDamage -> managed NextGen pre -> legacy -> native AfterDamage.

This scorer covers the witness-only seam in NextGenNativeWitness. It is not evidence
of a production plugin registration API: the fixture reaches the live host by reflection.
"""
import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

# Keep the witness scorer importable under `python -I`, which does not add the
# script directory to sys.path.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from boot_provenance import boot_environment, read_object, verify_inputs

CASE = ("slforge::tests::public_api::nextgen_native_on::"
        "nextgen_native_on_applies_pre_and_posts_once")
PROBE = "NextGenNativeWitness.dll"
PLUGIN_ID = "conformance.q05"
PLAYER = 1
DATA_FILES = {"schema/schema.json", "world/identities.json", "world/mapgen.json",
              "world/roles.json", "world/items.json"}
SCRUB = ("SLFORGE_PRIVATE_GENERATOR_COHORT", "SLFORGE_PRIVATE_FACILITY_COHORT",
         "SLFORGE_PRIVATE_GREENFIELD_COMMANDS", "SLFORGE_PRIVATE_BEFORE_DAMAGE",
         "SLFORGE_PRIVATE_ROUND_COHORT", "SLFORGE_NEXTGEN_BEFORE_DAMAGE",
         "SLFORGE_PRIVATE_AFTER_DAMAGE", "SLFORGE_BEFORE_DAMAGE_CASE",
         "SLFORGE_NEXTGEN_Q05")
MANAGED_RE = re.compile(r"SLFORGE_NEXTGEN_Q05_MANAGED=(\{[^\r\n]+\})")
RECEIPT_RE = re.compile(r"SLFORGE_NEXTGEN_Q05=(\{[^\r\n]+\})")


def need(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def run_witness(args, host, manifest, fixture, fixture_sha, manifest_sha, base_env):
    stage = args.output / "q05"
    package = stage / "plugins" / PLUGIN_ID
    package.mkdir(parents=True)
    for name in ("configs", "data"):
        (stage / name).mkdir()
    (package / PROBE).write_bytes(fixture)
    package_manifest = {"id": PLUGIN_ID, "apiVersion": 2, "entryAssembly": PROBE,
                        "entryType": "NextGenNativeWitness"}
    (package / "plugin.json").write_text(json.dumps(package_manifest), encoding="utf-8")

    env = dict(base_env)
    for flag in SCRUB:
        env.pop(flag, None)
    env.update({
        "SLFORGE_PUBLIC_API_FIXTURE": str(stage),
        "SLRUSTED_TEST_DATA": str(args.data),
        "SLFORGE_NETHOST": str(args.nethost),
        "SLFORGE_GAMEPLAY_HOST": str(host),
        "SLFORGE_NEXTGEN_BEFORE_DAMAGE": "1",
        "SLFORGE_PRIVATE_BEFORE_DAMAGE": "1",
        "SLFORGE_PRIVATE_AFTER_DAMAGE": "1",
        "SLFORGE_NEXTGEN_Q05": "on",
    })
    argv = [str(args.test_bin), CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
    (stage / "command.json").write_text(json.dumps({
        "argv": argv, "host_sha256": sha(host), "fixture_sha256": fixture_sha,
        "input_manifest_sha256": manifest_sha, "required_flags": {
            "SLFORGE_NEXTGEN_BEFORE_DAMAGE": "1",
            "SLFORGE_PRIVATE_BEFORE_DAMAGE": "1",
            "SLFORGE_PRIVATE_AFTER_DAMAGE": "1",
        },
    }, indent=2), encoding="utf-8")

    with (stage / "stdout.log").open("xb") as out, (stage / "stderr.log").open("xb") as err:
        proc = subprocess.run(argv, cwd=stage, env=env, stdout=out, stderr=err, timeout=120)
    raw = (stage / "stdout.log").read_text(encoding="utf-8")
    errs = (stage / "stderr.log").read_text(encoding="utf-8")

    need(proc.returncode == 0, f"Q-05 test exited {proc.returncode}")
    need(raw.count("test result: ok. 1 passed;") == 1, "no single passing Q-05 test result")

    receipts = RECEIPT_RE.findall(raw)
    need(len(receipts) == 1, "expected exactly one native Q-05 receipt")
    receipt = read_object(receipts[0].encode())
    need(set(receipt) == {"mode", "nextgen_flag", "offer_bytes", "offer_pre_registered",
                          "health_before", "health_after", "before", "after"},
         "unexpected native receipt shape")
    need(receipt["mode"] == "native-on" and receipt["nextgen_flag"] == "on",
         "native receipt does not identify the ON case")
    need(receipt["offer_pre_registered"] is True,
         "the offer does not carry the native BeforeDamage callback row")
    need(number(receipt["offer_bytes"]) and receipt["offer_bytes"] >= 688,
         "offer is not the tail-bearing v2 event table")
    need(number(receipt["health_before"]) and receipt["health_before"] > 25.0,
         "unexpected starting health")
    need(number(receipt["health_after"]) and abs(
        (receipt["health_before"] - receipt["health_after"]) - 5.0) <= 1e-6,
         "health did not fall by exactly the single committed 5.0 hit")

    before = receipt["before"]
    after = receipt["after"]
    need(isinstance(before, list) and len(before) == 3, "native Before view is malformed")
    need(isinstance(after, list) and len(after) == 5, "native After view is malformed")
    need(number(before[0]) and abs(before[0] - 5.0) <= 1e-6,
         "native Before did not see the final committed amount")
    need(before[1] is False, "the witness vetoed the hit")
    need(isinstance(before[2], int) and not isinstance(before[2], bool) and before[2] > 0,
         "the native Before admission id is missing")
    need(after[0] == before[2], "native Before and After ids do not correlate")
    need(number(after[1]) and abs(after[1] - 10.0) <= 1e-6,
         "native After did not retain the original amount")
    need(number(after[2]) and abs(after[2] - 5.0) <= 1e-6,
         "native After applied amount is not the final pre amount")
    need(after[3] is False, "the hit must not report killed")
    need(after[4] == PLAYER, "the After view names the wrong victim")

    managed_receipts = MANAGED_RE.findall(raw)
    need(len(managed_receipts) == 4, "expected exactly four managed witness markers")
    managed = [json.loads(value) for value in managed_receipts]
    phases = [row.get("phase") for row in managed]
    need(phases == ["ready", "pre", "legacy", "post"],
         f"managed witness phases/order are wrong: {phases}")
    seqs = [row.get("seq") for row in managed]
    need(all(isinstance(seq, int) and not isinstance(seq, bool) for seq in seqs)
         and seqs == sorted(seqs) and len(set(seqs)) == len(seqs),
         "managed witness sequence is not strictly ordered")
    ready, pre, legacy, post = managed
    need(set(ready) == {"phase", "nextGen", "after", "seq"}
         and ready["nextGen"] is True and ready["after"] is True,
         "managed nextgen pre/after routes were not both installed")
    need(set(pre) == {"phase", "damageId", "original", "next", "seq"}
         and isinstance(pre["damageId"], str) and pre["damageId"]
         and pre["original"] == 10.0 and pre["next"] == 8.0,
         "managed NextGen pre did not map 10 -> 8 on one id")
    need(set(legacy) == {"phase", "seed", "next", "seq"}
         and legacy["seed"] == 8.0 and legacy["next"] == 5.0,
         "legacy Hurting did not observe 8 and map it to 5")
    need(set(post) == {"phase", "damageId", "original", "applied", "seq"}
         and post["damageId"] == pre["damageId"]
         and post["original"] == 10.0 and post["applied"] == 5.0,
         "managed NextGen post did not correlate original 10 with applied 5")

    need("invalid managed" not in raw and "invalid managed" not in errs,
         "host reported an invalid managed seam response")
    need(raw.count("SLForge: started: 1 active, 0 refused.") == 1,
         "host did not start exactly the one witness plugin")
    need(raw.count("greenfield shutdown acknowledged") == 1,
         "the native runtime did not acknowledge the clean stop")

    return {
        "argv": argv,
        "exit": proc.returncode,
        "receipt": receipt,
        "managed": managed,
        "host_sha256": sha(host),
        "fixture_sha256": fixture_sha,
        "input_manifest_sha256": manifest_sha,
        "stdout_sha256": sha(stage / "stdout.log"),
        "stderr_sha256": sha(stage / "stderr.log"),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("test-bin", "nethost", "data", "green-host", "fixture", "manifest", "output"):
        parser.add_argument("--" + key, type=lambda value: Path(value).resolve(), required=True)
    parser.add_argument("--fixture-sha256", required=True,
                        help="hash of the one witness fixture build")
    args = parser.parse_args()

    hosts = {"green": (args.green_host, "SLForge.Host.Game.dll")}
    native = {"test_bin": args.test_bin, "nethost": args.nethost}
    manifest_bytes = args.manifest.read_bytes()
    manifest = read_object(manifest_bytes)
    manifest_sha = hashlib.sha256(manifest_bytes).hexdigest()
    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)

    fixture = args.fixture.read_bytes()
    fixture_sha = hashlib.sha256(fixture).hexdigest()
    need(args.fixture.name == PROBE and fixture_sha == args.fixture_sha256.lower(),
         "expected the SHA-pinned NextGenNativeWitness.dll")
    need(not any(args.output.is_relative_to(root) for root in
                 (args.data, args.fixture.parent, args.test_bin.parent, args.green_host.parent)),
         "Output overlaps immutable inputs")

    args.output.mkdir(parents=True)
    base_env = boot_environment()
    (args.output / "input-manifest.json").write_bytes(manifest_bytes)
    row = run_witness(args, args.green_host, manifest, fixture, fixture_sha, manifest_sha, base_env)

    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    need(hashlib.sha256(args.manifest.read_bytes()).hexdigest() == manifest_sha,
         "input manifest changed mid-witness")
    need(hashlib.sha256(args.fixture.read_bytes()).hexdigest() == fixture_sha,
         "NextGenNativeWitness.dll changed mid-witness")

    result = {
        "version": 1,
        "mode": "native-on",
        "witness_only_registration": True,
        "input_manifest_sha256": manifest_sha,
        "fixture_sha256": fixture_sha,
        "result": row,
    }
    (args.output / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print("PASS: Q-05 native ON witness (witness-only registration; not production registration)")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        raise SystemExit(f"Q-05 FAIL: {error}")
