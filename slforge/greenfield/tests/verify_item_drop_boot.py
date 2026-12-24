"""Score a committed ItemDropped in active and sealed-empty Greenfield."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

from boot_provenance import boot_environment, read_object, verify_inputs

CASE = ("slforge::tests::public_api::drop_boot::"
        "committed_normal_drop_is_delivered_on_first_owner_tick_and_survives_managed_stop")
PROBE = "FixturePlugin.dll"
PLUGIN_ID = "witness.drop"
FIELDS = ["connection_id", "net_id", "player_id", "incarnation", "serial",
          "item_type", "pickup_net_id", "reason"]
DATA_FILES = {"schema/schema.json", "world/identities.json", "world/mapgen.json",
              "world/roles.json", "world/items.json"}


def decode_fields(payload):
    values = [int(value) for value in payload.split(",")]
    if len(values) != len(FIELDS):
        raise ValueError(f"malformed drop witness: {payload}")
    return dict(zip(FIELDS, values))


def run(args, image, name, host, subscribed, host_sha256, environment):
    run_dir = args.output / name
    run_dir.mkdir()
    for part in ["configs", "data", "plugins"]:
        (run_dir / part).mkdir()
    if subscribed:
        package = run_dir / "plugins" / PLUGIN_ID
        package.mkdir()
        (package / PROBE).write_bytes(image)
        (package / "plugin.json").write_text(json.dumps({
            "id": PLUGIN_ID, "apiVersion": 2, "entryAssembly": PROBE, "entryType": "DropWitness",
        }), encoding="utf-8")

    env = dict(environment, SLFORGE_PUBLIC_API_FIXTURE=str(run_dir), SLRUSTED_TEST_DATA=str(args.data),
               SLFORGE_NETHOST=str(args.nethost), SLFORGE_GAMEPLAY_HOST=str(host), SLFORGE_DROP_CASE=name)
    # This selector calls the ordinary drop-command/update path in the Rust Session; no sockets.
    with (run_dir / "stdout.txt").open("wb") as out, (run_dir / "stderr.txt").open("wb") as err:
        code = subprocess.run(
            [args.test_bin, CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"],
            cwd=run_dir, env=env, stdout=out, stderr=err, timeout=60, check=False,
        ).returncode
    output = (run_dir / "stdout.txt").read_text(encoding="utf-8", errors="replace")
    return score_output(output, code, name, subscribed, host_sha256, run_dir)


def score_output(output, code, name, subscribed, host_sha256, run_dir):
    matches = re.findall(r"SLFORGE_ITEM_DROP_BOOT=(\{[^\r\n]+\})", output)
    if code or len(matches) != 1 or "test result: ok. 1 passed;" not in output:
        raise ValueError(f"{run_dir}: exit={code}, exact-run receipt missing; see stdout.txt and stderr.txt")
    receipt = json.loads(matches[0])
    if (receipt["case"] != name or receipt["managed_route_at_start"] is not subscribed
            or type(receipt["managed_calls"]) is not int
            or receipt["managed_calls"] != int(subscribed)):
        raise ValueError(f"{run_dir}: wrong owner/route or managed delivery count")
    for phase in ["before_stop", "after_stop"]:
        event = receipt["native_" + phase]
        if (receipt["quantity_" + phase] != 1 or event["reason"] != 0
                or min(event["serial"], event["pickup_net_id"]) <= 0):
            raise ValueError(f"{run_dir}: changed ordinary drop semantics in {phase}")
    witness_matches = list(re.finditer(
        r"SLFORGE_DROP_WITNESS:([0-9a-f]{32}):([^:\s]+):([^:\s]+):([^\r\n]*)", output))
    rows = [match.groups() for match in witness_matches]
    begins = [match.start() for match in re.finditer(r"(?m)^SLFORGE_DROP_BOUNDARY:first-owner-tick-begin\r?$", output)]
    ends = [match.start() for match in re.finditer(r"(?m)^SLFORGE_DROP_BOUNDARY:first-owner-tick-end\r?$", output)]
    if len(begins) != 1 or len(ends) != 1 or begins[0] >= ends[0]:
        raise ValueError(f"{run_dir}: missing or misordered first-owner-tick markers")
    if subscribed:
        if ([row[1:3] for row in rows] != [(PLUGIN_ID, stage) for stage in ("enable", "typed", "disable")]
                or len({row[0] for row in rows}) != 1 or rows[0][3] != "" or rows[2][3] != "1"):
            raise ValueError(f"{run_dir}: missing, duplicate, reordered, or retired drop callback")
        enable, typed, disable = (match.start() for match in witness_matches)
        if not (enable < begins[0] < typed < ends[0] < disable):
            raise ValueError(f"{run_dir}: managed callbacks escaped the first owner tick")
        for _, _, _, payload in rows[1:2]:
            if decode_fields(payload) != receipt["native_before_stop"]:
                raise ValueError(f"{run_dir}: managed drop differs from independently checked native fields")
    else:
        # Greenfield's startup label changed at eb67d5f3. Its sealed-empty
        # roster is an independent check, while the native selector verifies
        # has_handlers before its own subscription, zero costs, and shutdown.
        if (rows or output.count("SLForge: started: 0 active, 0 refused.") != 1
                or len(re.findall(r"(?m)^SLForge: greenfield startup complete; managed routes: [0-9]+ registered, empty roster sealed\r?$", output)) != 1
                or output.count("SLForge: greenfield shutdown acknowledged") != 1):
            raise ValueError(f"{run_dir}: the empty owner did not prove the route was absent")
    receipt["managed_order"] = [row[2] for row in rows]
    receipt["host_sha256"] = host_sha256
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ["test-bin", "green-host", "nethost", "data", "fixture", "output"]:
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--fixture-sha256", required=True, help="hash of the one FixturePlugin build used for both Greenfield arms")
    parser.add_argument("--manifest", type=lambda s: Path(s).resolve(), required=True,
                        help="version 1 boot pins with one managed key green")
    args = parser.parse_args()
    hosts = {

        "green": (args.green_host, "SLForge.Host.Game.dll"),
    }
    native = {"test_bin": args.test_bin, "nethost": args.nethost}
    if any(args.output.is_relative_to(root) for root in [args.data, *(path.parent for path, _ in hosts.values())]):
        raise ValueError("The output must be separate from the pinned input directories")
    environment = boot_environment()
    image = args.fixture.read_bytes()
    fixture_sha256 = hashlib.sha256(image).hexdigest()
    if args.fixture.name != PROBE or fixture_sha256 != args.fixture_sha256.lower():
        raise ValueError("the drop witness must be the same SHA-pinned FixturePlugin.dll")
    manifest_bytes = args.manifest.read_bytes()
    manifest = read_object(manifest_bytes)
    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    host_hashes = {product: manifest["managed"][product][entry] for product, (_, entry) in hosts.items()}
    args.output.mkdir()
    (args.output / "input-manifest.json").write_bytes(manifest_bytes)
    cases = [
        run(args, image, case, hosts[product][0], subscribed, host_hashes[product], environment)
        for case, product, subscribed in [
            ("green", "green", True), ("green-empty", "green", False),
        ]
    ]
    # Absolute running-game IDs belong to each process. Each managed payload
    # already matched those exact IDs; compare the gameplay stimulus/outcome here.
    signatures = [
        [(receipt["native_" + phase]["item_type"], receipt["native_" + phase]["reason"], receipt["quantity_" + phase])
         for phase in ("before_stop", "after_stop")]
        for receipt in cases
    ]
    if any(signature != signatures[0] for signature in signatures[1:]):
        raise ValueError(f"the drop stimulus or observed transfer changed between arms: {signatures}")
    # The summary attests the pinned application inputs, not the installed CLR's loaded modules.
    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    result = {
        "test_bin_sha256": manifest["native"]["test_bin"], "nethost_sha256": manifest["native"]["nethost"],
        "input_manifest_sha256": hashlib.sha256(manifest_bytes).hexdigest(),
        "fixture_sha256": fixture_sha256, "data_sha256": manifest["data"],
        "cases": cases,
    }
    (args.output / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        sys.exit(str(error))
