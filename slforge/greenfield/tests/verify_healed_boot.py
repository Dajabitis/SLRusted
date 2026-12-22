"""Run the installed greenfield Host against four real game heals; score the plugins' own stdout."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

CASE = "slforge::tests::public_api::greenfield_healed_boot::committed_heal_reaches_only_interested_generations_until_stop"
PROBE = "FixturePlugin.dll"


def run_case(args, image, count, subscriptions):
    run = args.output / f"{count}-{subscriptions}"
    run.mkdir()
    for part in ["configs", "data", "plugins"]:
        (run / part).mkdir()
    ids = ["conformance.healed" if count == 1 else f"conformance.healed.{i:03}" for i in range(count)]
    for i, plugin_id in enumerate(ids):
        folder = run / "plugins" / plugin_id
        folder.mkdir()
        (folder / PROBE).write_bytes(image)
        manifest = {"id": plugin_id, "apiVersion": 2, "entryAssembly": PROBE,
                    "entryType": "HealedOwnerWitness" if i < subscriptions else "IdleHealedOwnerWitness"}
        (folder / "plugin.json").write_text(json.dumps(manifest), encoding="utf-8")
    env = dict(os.environ, SLFORGE_PUBLIC_API_FIXTURE=str(run), SLRUSTED_TEST_DATA=str(args.data),
               SLFORGE_NETHOST=str(args.nethost), SLFORGE_GAMEPLAY_HOST=str(args.host),
               SLFORGE_ARCH_PLUGINS=str(count), SLFORGE_ARCH_SUBSCRIPTIONS=str(subscriptions))
    # No server process or sockets; this ignored test calls the ordinary Runtime::start and health setter.
    with (run / "stdout.txt").open("wb") as out, (run / "stderr.txt").open("wb") as err:
        code = subprocess.run([args.test_bin, CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"],
                              cwd=run, env=env, stdout=out, stderr=err, timeout=60, check=False).returncode
    output = (run / "stdout.txt").read_text(encoding="utf-8", errors="replace")
    witness = re.findall(r"GREENFIELD_BOOT_HEAL plugins=(\d+) subscriptions=(\d+) crossings=(\d+) payload=([0-9a-f]{56})", output)
    if code or len(witness) != 1 or "test result: ok. 1 passed;" not in output:
        raise ValueError(f"{run}: exit={code}, single-run receipt missing; see stdout.txt and stderr.txt")
    n, s, crossed, payload = witness[0]
    if (int(n), int(s), int(crossed)) != (count, subscriptions, int(subscriptions > 0)):
        raise ValueError(f"{run}: wrong native crossing witness: {witness}")
    actual = re.findall(r"SLFORGE_ARCH_TRACE:([^:\s]+):([^\s]+)", output)
    expected = [(plugin_id, payload) for plugin_id in ids[:subscriptions]]
    startup = f"SLForge: started: {count} active, 0 refused."
    if actual != expected or output.count(startup) != 1 or output.count("GREENFIELD_BOOT_HEAL_STOP native=2 post_stop_crossings=0") != 1:
        raise ValueError(f"{run}: roster, ordered plugin output or stop witness mismatch: {actual}")
    return {"plugins": count, "subscriptions": subscriptions, "crossings": int(crossed),
            "ordered_ids": [plugin_id for plugin_id, _ in actual], "payload_hex": payload, "exit": code}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ["test-bin", "host", "nethost", "data", "probe", "output"]:
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    parser.add_argument("--probe-sha256", required=True)
    args = parser.parse_args()
    image = args.probe.read_bytes()
    if args.probe.name != PROBE or hashlib.sha256(image).hexdigest() != args.probe_sha256.lower():
        raise ValueError("Expected the pinned Healed witness DLL from the current SDK build")
    for path in [args.test_bin, args.host, args.nethost, args.data / "schema" / "schema.json"]:
        if not path.is_file():
            raise FileNotFoundError(path)
    args.output.mkdir()  # a fresh directory; never reuse an old result or package
    rows = [run_case(args, image, n, s) for n, s in [(0, 0), (1, 0), (1, 1), (5, 5)]]
    (args.output / "summary.json").write_text(json.dumps(rows, indent=2), encoding="utf-8")
    print(json.dumps(rows))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        sys.exit(str(error))
