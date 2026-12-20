"""Score a committed ItemPickedUp in Named, Greenfield and sealed-empty Greenfield."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

CASE = ("slforge::tests::public_api::pickup_boot::"
        "committed_search_pickup_is_delivered_once_and_survives_managed_stop")
PROBE = "FixturePlugin.dll"
PLUGIN_ID = "witness.pickup"
FIELDS = ["connection_id", "net_id", "player_id", "incarnation", "serial",
          "item_type", "pickup_net_id", "from_locker", "source"]


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def decode_fields(payload):
    values = [int(value) for value in payload.split(",")]
    if len(values) != len(FIELDS) or values[7] not in (0, 1):
        raise ValueError(f"malformed pickup witness: {payload}")
    values[7] = bool(values[7])
    return dict(zip(FIELDS, values))


def run(args, image, name, host, subscribed):
    run_dir = args.output / name
    run_dir.mkdir()
    for part in ["configs", "data", "plugins"]:
        (run_dir / part).mkdir()
    if subscribed:
        package = run_dir / "plugins" / PLUGIN_ID
        package.mkdir()
        (package / PROBE).write_bytes(image)
        (package / "plugin.json").write_text(json.dumps({
            "id": PLUGIN_ID, "apiVersion": 1, "entryAssembly": PROBE, "entryType": "PickupWitness",
        }), encoding="utf-8")

    env = dict(os.environ, SLFORGE_PUBLIC_API_FIXTURE=str(run_dir), SLRUSTED_TEST_DATA=str(args.data),
               SLFORGE_NETHOST=str(args.nethost), SLFORGE_GAMEPLAY_HOST=str(host), SLFORGE_PICKUP_CASE=name)
    # This selector calls the ordinary search/update path in the Rust Session; no sockets.
    with (run_dir / "stdout.txt").open("wb") as out, (run_dir / "stderr.txt").open("wb") as err:
        code = subprocess.run(
            [args.test_bin, CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"],
            cwd=run_dir, env=env, stdout=out, stderr=err, timeout=60, check=False,
        ).returncode
    output = (run_dir / "stdout.txt").read_text(encoding="utf-8", errors="replace")
    matches = re.findall(r"SLFORGE_ITEM_PICKUP_BOOT=(\{[^\r\n]+\})", output)
    if code or len(matches) != 1 or "test result: ok. 1 passed;" not in output:
        raise ValueError(f"{run_dir}: exit={code}, exact-run receipt missing; see stdout.txt and stderr.txt")
    receipt = json.loads(matches[0])
    if (receipt["case"] != name or receipt["managed_route_at_start"] != subscribed
            or receipt["managed_calls"] != int(subscribed)):
        raise ValueError(f"{run_dir}: wrong owner/route or managed delivery count")
    for phase in ["before_stop", "after_stop"]:
        event = receipt["native_" + phase]
        if receipt["quantity_" + phase] != 1 or event["source"] != 0 or event["from_locker"]:
            raise ValueError(f"{run_dir}: changed search transfer semantics in {phase}")
    rows = re.findall(r"SLFORGE_PICKUP_WITNESS:([0-9a-f]{32}):([^:\s]+):([^:\s]+):([^\r\n]*)", output)
    if subscribed:
        if ([row[1:3] for row in rows] != [(PLUGIN_ID, stage) for stage in ("enable", "typed", "virtual", "disable")]
                or len({row[0] for row in rows}) != 1 or rows[0][3] != "" or rows[3][3] != "1,1"):
            raise ValueError(f"{run_dir}: missing, duplicate, reordered, or retired pickup callback")
        for _, _, _, payload in rows[1:3]:
            if decode_fields(payload) != receipt["native_before_stop"]:
                raise ValueError(f"{run_dir}: managed pickup differs from independently checked native fields")
    elif rows or "ItemPickedUp native-only" not in output:
        raise ValueError(f"{run_dir}: the empty owner did not prove the route was absent")
    receipt["managed_order"] = [row[2] for row in rows]
    receipt["host_sha256"] = sha(host)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ["test-bin", "named-host", "green-host", "nethost", "data", "fixture", "output"]:
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--fixture-sha256", required=True, help="hash of the one FixturePlugin build used for both arms")
    args = parser.parse_args()
    data_files = ["schema/schema.json", "world/identities.json", "world/mapgen.json",
                  "world/roles.json", "world/items.json"]
    for path in [args.test_bin, args.named_host, args.green_host, args.nethost, args.fixture,
                 *(args.data / name for name in data_files)]:
        if not path.is_file():
            raise FileNotFoundError(path)
    image = args.fixture.read_bytes()
    if args.fixture.name != PROBE or hashlib.sha256(image).hexdigest() != args.fixture_sha256.lower():
        raise ValueError("the pickup witness must be the same SHA-pinned FixturePlugin.dll")
    if sha(args.named_host) == sha(args.green_host):
        raise ValueError("expected distinct exact Named and Greenfield products")
    args.output.mkdir()
    cases = [run(args, image, name, host, subscribed) for name, host, subscribed in [
        ("named", args.named_host, True), ("green", args.green_host, True), ("green-empty", args.green_host, False),
    ]]
    # Absolute running-game IDs belong to each process. Each managed payload
    # already matched those exact IDs; compare the gameplay stimulus/outcome here.
    signatures = [
        [(receipt["native_" + phase]["item_type"], receipt["native_" + phase]["source"], receipt["quantity_" + phase])
         for phase in ("before_stop", "after_stop")]
        for receipt in cases
    ]
    if any(signature != signatures[0] for signature in signatures[1:]):
        raise ValueError(f"the search stimulus or observed transfer changed between arms: {signatures}")
    result = {
        "test_bin_sha256": sha(args.test_bin), "nethost_sha256": sha(args.nethost),
        "fixture_sha256": args.fixture_sha256.lower(), "data_sha256": {name: sha(args.data / name) for name in data_files},
        "cases": cases,
    }
    (args.output / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        sys.exit(str(error))
