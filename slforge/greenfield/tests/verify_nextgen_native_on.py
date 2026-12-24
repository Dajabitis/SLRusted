"""Score Q-05: native ON BeforeDamage -> managed NextGen pre -> legacy -> native AfterDamage.

This scorer covers the supported plugin registration path in NextGenNativeWitness:
the fixture obtains SLForge.NextGen.Runtime.Hosting.INextGenPluginRegistration from
Context.Services and registers both NextGen handlers through it. The old reflection-
seam witness does not emit the required registration marker and is refused.

The Q-05 fixture package declares sharedAssemblies and carries the two host-pinned
NextGen contract DLLs from the green host directory. This uses the loader's supported
shared-contract route (SidecarPackages.Pin -> SharedContracts.Capture); it is not a
private dependency snapshot. The source and package copies are hash-pinned.

Input paths accept native Windows paths on Windows and, when run from WSL/Linux, also
Windows drive paths (D:\\...) or \\\\wsl$\\<distro>\\... paths.
"""
import argparse
import hashlib
import json
import os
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
SHARED_CONTRACTS = ("SLForge.NextGen.Runtime.dll", "SLForge.NextGen.Contracts.dll")
SHARED_LOADER_ROUTE = "plugin.json sharedAssemblies -> SidecarPackages.Pin -> SharedContracts.Capture"
DATA_FILES = {"schema/schema.json", "world/identities.json", "world/mapgen.json",
              "world/roles.json", "world/items.json"}
SCRUB = ("SLFORGE_PRIVATE_GENERATOR_COHORT", "SLFORGE_PRIVATE_FACILITY_COHORT",
         "SLFORGE_PRIVATE_GREENFIELD_COMMANDS", "SLFORGE_PRIVATE_BEFORE_DAMAGE",
         "SLFORGE_PRIVATE_ROUND_COHORT", "SLFORGE_NEXTGEN_BEFORE_DAMAGE",
         "SLFORGE_PRIVATE_AFTER_DAMAGE", "SLFORGE_BEFORE_DAMAGE_CASE",
         "SLFORGE_NEXTGEN_Q05")
MANAGED_RE = re.compile(r"SLFORGE_NEXTGEN_Q05_MANAGED=(\{[^\r\n]+\})")
RECEIPT_RE = re.compile(r"SLFORGE_NEXTGEN_Q05=(\{[^\r\n]+\})")
REGISTRATION_KIND = "supported-production"
REGISTRATION_API = "SLForge.NextGen.Runtime.Hosting.INextGenPluginRegistration"
REGISTRATION_REQUIREMENT = {
    "kind": REGISTRATION_KIND,
    "api": REGISTRATION_API,
    "required_marker_phase": "registration",
    "reflection_seam_accepted": False,
}


def need(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def shared_contract_sources(host):
    """Validate and hash the two host-pinned NextGen shared contracts."""
    hashes = {}
    for name in SHARED_CONTRACTS:
        path = host.parent / name
        need(path.is_file(), f"host-pinned shared contract is missing beside the host: {path}")
        need(path.stat().st_size > 0, f"host-pinned shared contract is empty: {path}")
        hashes[name] = sha(path)
    return hashes


def stage_shared_contracts(host, package, source_hashes):
    """Copy the host-pinned shared contracts into the fixture package and pin both copies."""
    files = {}
    for name in SHARED_CONTRACTS:
        source = host.parent / name
        need(source.is_file(), f"host-pinned shared contract is missing beside the host: {source}")
        data = source.read_bytes()
        need(hashlib.sha256(data).hexdigest() == source_hashes[name],
             f"host-pinned shared contract changed before staging: {name}")
        target = package / name
        target.write_bytes(data)
        need(target.is_file(), f"staged shared contract is missing from the package: {target}")
        package_sha = sha(target)
        need(package_sha == source_hashes[name],
             f"staged shared contract differs from the host pin: {name}")
        files[name] = {
            "source": str(source),
            "source_sha256": source_hashes[name],
            "package": str(target),
            "package_sha256": package_sha,
        }
    return {
        "declarations": list(SHARED_CONTRACTS),
        "loader_route": SHARED_LOADER_ROUTE,
        "files": files,
    }


def verify_staged_shared_contracts(shared):
    """Re-pin the package copies after the witness run."""
    for name, pins in shared["files"].items():
        target = Path(pins["package"])
        need(target.is_file(), f"staged shared contract disappeared during the witness run: {target}")
        need(sha(target) == pins["package_sha256"],
             f"staged shared contract changed during the witness run: {name}")


_WINDOWS_DRIVE = re.compile(r"^([A-Za-z]):[\\/](.*)$")
_WSL_UNC = re.compile(r"^\\\\(?:wsl\$|wsl\.localhost)\\([^\\]+)\\(.*)$", re.IGNORECASE)


def wsl_to_posix_path(value):
    """Translate a Windows path passed to WSL/Linux; leave POSIX paths alone."""
    text = os.fspath(value)
    drive = _WINDOWS_DRIVE.match(text)
    if drive:
        rest = drive.group(2).replace("\\", "/")
        return f"/mnt/{drive.group(1).lower()}/{rest}"
    unc = _WSL_UNC.match(text)
    if unc:
        distro = os.environ.get("WSL_DISTRO_NAME")
        if distro and distro.casefold() != unc.group(1).casefold():
            raise ValueError(
                f"WSL path names {unc.group(1)!r} but this process runs in {distro!r}")
        return "/" + unc.group(2).replace("\\", "/")
    return text


def cli_path(value):
    text = os.fspath(value)
    if os.name != "nt":
        text = wsl_to_posix_path(text)
    return Path(text).resolve()


def build_input_manifest(test_bin, nethost, green_host, data):
    """Build the Stage 3-compatible Q-05 input pin manifest from current files."""
    need(test_bin.is_file(), f"test binary is missing: {test_bin}")
    need(nethost.is_file(), f"nethost is missing: {nethost}")
    need(green_host.is_file(), f"green host is missing: {green_host}")
    host_files = sorted((path for path in green_host.parent.iterdir() if path.is_file()),
                        key=lambda path: path.name)
    return {
        "version": 1,
        "native": {"test_bin": sha(test_bin), "nethost": sha(nethost)},
        "managed": {"green": {path.name: sha(path) for path in host_files}},
        "data": {name: sha(data.joinpath(*name.split("/"))) for name in sorted(DATA_FILES)},
    }


def number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def run_witness(args, host, manifest, fixture, fixture_sha, manifest_sha, base_env, shared_hashes):
    stage = args.output / "q05"
    package = stage / "plugins" / PLUGIN_ID
    package.mkdir(parents=True)
    for name in ("configs", "data"):
        (stage / name).mkdir()
    (package / PROBE).write_bytes(fixture)
    package_manifest = {"id": PLUGIN_ID, "apiVersion": 2, "entryAssembly": PROBE,
                        "entryType": "NextGenNativeWitness",
                        "sharedAssemblies": list(SHARED_CONTRACTS)}
    (package / "plugin.json").write_text(json.dumps(package_manifest), encoding="utf-8")
    shared = stage_shared_contracts(host, package, shared_hashes)
    need(package_manifest["sharedAssemblies"] == list(SHARED_CONTRACTS),
         "fixture package manifest does not declare the required shared contracts")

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
        "input_manifest_sha256": manifest_sha, "registration": REGISTRATION_REQUIREMENT,
        "shared_contracts": shared,
        "required_flags": {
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
    need(len(managed_receipts) == 5,
         "expected five managed witness markers from the supported-registration witness; "
         "the old reflection-seam witness is refused")
    managed = [json.loads(value) for value in managed_receipts]
    phases = [row.get("phase") for row in managed]
    need(phases == ["registration", "ready", "pre", "legacy", "post"],
         f"managed witness phases/order are wrong: {phases}")
    seqs = [row.get("seq") for row in managed]
    need(all(isinstance(seq, int) and not isinstance(seq, bool) for seq in seqs)
         and seqs == sorted(seqs) and len(set(seqs)) == len(seqs),
         "managed witness sequence is not strictly ordered")
    registration, ready, pre, legacy, post = managed
    need(set(registration) == {"phase", "api", "before", "after", "seq"}
         and registration["api"] == REGISTRATION_API
         and registration["before"] is True and registration["after"] is True,
         "the supported-registration marker is absent or malformed")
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
    verify_staged_shared_contracts(shared)

    return {
        "argv": argv,
        "exit": proc.returncode,
        "registration": REGISTRATION_REQUIREMENT,
        "shared_contracts": shared,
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
        parser.add_argument("--" + key, type=cli_path, required=True)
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

    shared_hashes = shared_contract_sources(args.green_host)
    args.output.mkdir(parents=True)
    base_env = boot_environment()
    (args.output / "input-manifest.json").write_bytes(manifest_bytes)
    row = run_witness(args, args.green_host, manifest, fixture, fixture_sha, manifest_sha, base_env,
                      shared_hashes)

    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    need(hashlib.sha256(args.manifest.read_bytes()).hexdigest() == manifest_sha,
         "input manifest changed mid-witness")
    need(hashlib.sha256(args.fixture.read_bytes()).hexdigest() == fixture_sha,
         "NextGenNativeWitness.dll changed mid-witness")
    verify_staged_shared_contracts(row["shared_contracts"])

    result = {
        "version": 1,
        "mode": "native-on",
        "platform": sys.platform,
        "registration": REGISTRATION_REQUIREMENT,
        "shared_contracts": row["shared_contracts"],
        "witness_only_registration": False,
        "input_manifest_sha256": manifest_sha,
        "fixture_sha256": fixture_sha,
        "result": row,
    }
    (args.output / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print("PASS: Q-05 native ON witness (single-plugin supported registration; "
          "the Stage 4 multi-owner gate still requires separate evidence)")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        raise SystemExit(f"Q-05 FAIL: {error}")
