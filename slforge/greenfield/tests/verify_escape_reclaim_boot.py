"""Score a no-socket stock EscapeReclaim Session fixture on exact built products."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

from boot_provenance import boot_environment, read_object, verify_inputs

CASE = ("slforge::tests::public_api::escape_reclaim_boot::"
        "escape_reclaims_the_same_coin_after_drop_once_at_commit_and_after_stop")
PROBE = "FixturePlugin.dll"
DATA_FILES = {"schema/schema.json", "world/identities.json", "world/mapgen.json",
              "world/roles.json", "world/items.json"}
PACKAGES = {"drop": ("witness.drop", "DropWitness"), "pickup": ("witness.pickup", "PickupWitness")}
COMMON = ("connection_id", "net_id", "player_id", "incarnation", "serial", "item_type", "pickup_net_id")
FIELDS = {"drop": COMMON + ("reason",), "pickup": COMMON + ("from_locker", "source")}
ROW = re.compile(r"SLFORGE_(DROP|PICKUP)_WITNESS:([0-9a-f]{32}):([^:\s]+):([^:\s]+):([^\r\n]*)")


def exact_fields(payload, kind, event):
    values = tuple(int(value) for value in payload.split(","))
    return values == tuple(event[name] for name in FIELDS[kind])


def run(args, image, arm, host, subscribed, pins, base_env):
    scope = args.output / arm
    scope.mkdir()
    for part in ("configs", "data", "plugins"):
        (scope / part).mkdir()
    if subscribed:
        for plugin_id, entry in PACKAGES.values():
            package = scope / "plugins" / plugin_id
            package.mkdir()
            (package / PROBE).write_bytes(image)
            (package / "plugin.json").write_text(json.dumps({
                "id": plugin_id, "apiVersion": 2, "entryAssembly": PROBE, "entryType": entry,
            }), encoding="utf-8")
    env = dict(base_env, SLFORGE_PUBLIC_API_FIXTURE=str(scope), SLRUSTED_TEST_DATA=str(args.data),
               SLFORGE_NETHOST=str(args.nethost), SLFORGE_GAMEPLAY_HOST=str(host), SLFORGE_ESCAPE_CASE=arm)
    command = [str(args.test_bin), CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"]
    (scope / "argv.json").write_text(json.dumps(command, indent=2), encoding="utf-8")
    with (scope / "stdout.txt").open("xb") as out, (scope / "stderr.txt").open("xb") as err:
        code = subprocess.run(command, cwd=scope, env=env, stdout=out, stderr=err, timeout=60).returncode
    output = (scope / "stdout.txt").read_text(encoding="utf-8", errors="replace")
    matches = re.findall(r"SLFORGE_ESCAPE_RECLAIM_BOOT=(\{[^\r\n]+\})", output)
    if code or len(matches) != 1 or "test result: ok. 1 passed;" not in output:
        raise ValueError(f"{scope}: exit={code}, exact-run receipt missing")
    receipt = json.loads(matches[0])
    if (receipt["case"] != arm or receipt["managed_calls_each"] != int(subscribed)
            or receipt["managed_routes_at_start"] != [subscribed, subscribed]):
        raise ValueError(f"{scope}: unexpected backend or routes")
    for suffix in ("before_stop", "after_stop"):
        item = receipt["native_" + suffix]
        if (item["reason"] != 5 or item["source"] != 3 or item["from_locker"] is not False
                or item["item_type"] != 35 or min(item["net_id"], item["incarnation"], item["serial"],
                                                item["pickup_net_id"]) <= 0):
            raise ValueError(f"{scope}: wrong committed EscapeReclaim in {suffix}")
    phases = list(re.finditer(r"(?m)^SLFORGE_ESCAPE_COMMIT:(begin|end)\r?$", output))
    if [row[1] for row in phases] != ["begin", "end"]:
        raise ValueError(f"{scope}: wrong commit phase markers")
    witnesses = list(ROW.finditer(output))
    if subscribed:
        event_order = [(row[1].lower(), row[4]) for row in witnesses if row[4] == "typed"]
        if event_order != [("drop", "typed"), ("pickup", "typed")]:
            raise ValueError(f"{scope}: managed ordering/count differs")
        guids = set()
        for kind, (plugin_id, _) in PACKAGES.items():
            owned = [row for row in witnesses if row[1].lower() == kind]
            if (len(owned) != 3 or len({row[2] for row in owned}) != 1
                    or any(row[3] != plugin_id for row in owned)
                    or [row[4] for row in owned] != ["enable", "typed", "disable"]
                    or owned[0][5] or owned[-1][5] != "1"):
                raise ValueError(f"{scope}: wrong {kind} witness lifecycle")
            guids.add(owned[0][2])
            if not (owned[0].start() < phases[0].start() < owned[1].start()
                    < phases[1].start() < owned[2].start()):
                raise ValueError(f"{scope}: managed {kind} escaped commit tick")
            if not exact_fields(owned[1][5], kind, receipt["native_before_stop"]):
                raise ValueError(f"{scope}: managed {kind} payload differs from real native pair")
        if len(guids) != 2:
            raise ValueError(f"{scope}: expected two distinct witness instances")
    else:
        event_order = []
        if witnesses or not all(mark in output for mark in ("ItemPickedUp native-only", "ItemDropped native-only")):
            raise ValueError(f"{scope}: sealed-empty Host did not prove both routes absent")
    receipt.update(managed_order=event_order, host_sha256=pins[host.name], subprocess_exit=code)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("test-bin", "named-host", "green-host", "nethost", "data", "fixture", "output", "manifest"):
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--fixture-sha256", required=True,
                        help="hash of the FixturePlugin build staged for both subscribed arms")
    args = parser.parse_args()
    hosts = {"named": (args.named_host, "SLForge.InProcess.dll"),
             "green": (args.green_host, "SLForge.Host.Game.dll")}
    if any(args.output.is_relative_to(path) for path in
           (args.data, args.fixture.parent, args.test_bin.parent, args.named_host.parent, args.green_host.parent)):
        raise ValueError("use a fresh output directory apart from pinned products and data")
    fixture = args.fixture.read_bytes()
    fixture_sha256 = hashlib.sha256(fixture).hexdigest()
    if args.fixture.name != PROBE or fixture_sha256 != args.fixture_sha256.lower():
        raise ValueError("the escape witnesses must use the one SHA-pinned FixturePlugin.dll")
    native = {"test_bin": args.test_bin, "nethost": args.nethost}
    raw = args.manifest.read_bytes()
    manifest = read_object(raw)
    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    host_hashes = [manifest["managed"][product][entry] for product, (_, entry) in hosts.items()]
    if len(set(host_hashes)) != 2:
        raise ValueError("expected distinct pinned Named and Greenfield products")
    base_env = boot_environment()
    args.output.mkdir()
    (args.output / "input-manifest.json").write_bytes(raw)
    cases = [run(args, fixture, name, hosts[product][0], subscribed, manifest["managed"][product], base_env)
             for name, product, subscribed in (("named", "named", True), ("green", "green", True),
                                               ("green-empty", "green", False))]
    verify_inputs(manifest, native, hosts, args.data, DATA_FILES)
    if hashlib.sha256(args.fixture.read_bytes()).hexdigest() != fixture_sha256:
        raise ValueError("fixture changed during paired runs")
    result = {"test_bin_sha256": manifest["native"]["test_bin"], "nethost_sha256": manifest["native"]["nethost"],
              "input_manifest_sha256": hashlib.sha256(raw).hexdigest(), "fixture_sha256": fixture_sha256,
              "data_sha256": manifest["data"], "cases": cases}
    (args.output / "summary.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        sys.exit(str(error))
