"""Score production boot, two real COM18 edges and retirement in private ADS cases."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

CASE = ("slforge::tests::public_api::nvd_ads_fixture::ads_empty_boot::"
        "committed_ads_respects_only_a_proven_sealed_empty_roster")
PROBE = "ManagedArchitectureTrace.AdsProbes.dll"
PROBE_SHA = "26b6da9ae78cc269a66d130bd7a01f39753e5cebdf4e1f891dcfb7a9e307c081"
SUBSCRIBER_ID = "conformance.ads.000"


def hash_file(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def run_case(args, image, name, host, entry, crossed):
    run = args.output / name
    run.mkdir()
    for part in ["configs", "data", "plugins"]:
        (run / part).mkdir()
    refused = name == "sealed-refused"
    if entry:
        folder = run / "plugins" / SUBSCRIBER_ID
        folder.mkdir()
        (folder / PROBE).write_bytes(image)
        manifest = {"id": SUBSCRIBER_ID, "apiVersion": 999 if refused else 1,
                    "entryAssembly": PROBE, "entryType": entry}
        (folder / "plugin.json").write_text(json.dumps(manifest), encoding="utf-8")
    env = dict(os.environ, SLFORGE_PUBLIC_API_FIXTURE=str(run), SLRUSTED_TEST_DATA=str(args.data),
               SLFORGE_NETHOST=str(args.nethost), SLFORGE_GAMEPLAY_HOST=str(host),
               SLFORGE_ADS_EMPTY_CASE=name)
    # No server process or sockets; the selector uses the normal game ADS input and runtime.
    with (run / "stdout.txt").open("wb") as out, (run / "stderr.txt").open("wb") as err:
        code = subprocess.run([args.test_bin, CASE, "--exact", "--ignored", "--nocapture", "--test-threads=1"],
                              cwd=run, env=env, stdout=out, stderr=err, timeout=60, check=False).returncode
    output = (run / "stdout.txt").read_text(encoding="utf-8", errors="replace")
    witness = re.findall(r"GREENFIELD_ADS_EMPTY case=([a-z-]+) crossed=(\d+) first=([0-9a-f]{56}) second=([0-9a-f]{56})", output)
    if code or len(witness) != 1 or "test result: ok. 1 passed;" not in output:
        raise ValueError(f"{run}: exit={code}, single-run receipt missing; see stdout.txt and stderr.txt")
    case, observed, first, second = witness[0]
    if case != name or int(observed) != crossed or first[:-4] != second[:-4] or first[-4:] != "0100" or second[-4:] != "0000":
        raise ValueError(f"{run}: unexpected ADS crossing or committed payload {witness}")
    matches = re.findall(r"SLFORGE_ADS_TRACE:([^:\s]+):([^\s]+)", output)
    expected = [(SUBSCRIBER_ID, first), (SUBSCRIBER_ID, second)] if name == "live-subscribed" else []
    startup = f"SLForge: started: {int(entry is not None and not refused)} active, {int(refused)} refused."
    sealed = "ADS native-only: sealed empty roster"
    retired = "GREENFIELD_ADS_EMPTY_STOP native=3 managed_after=0"
    if matches != expected or output.count(startup) != 1 or output.count(sealed) != int(crossed == 0) or output.count(retired) != 1:
        raise ValueError(f"{run}: roster, ordered plugin output, seal or retirement mismatch")
    if refused and "unsupported entry, API version" not in (run / "stderr.txt").read_text(encoding="utf-8", errors="replace"):
        raise ValueError(f"{run}: expected the unchanged explicit package refusal")
    return {"case": name, "host_sha": hash_file(host), "crossings": crossed,
            "ordered_plugin_events": matches, "payloads": [first, second], "exit": code}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ["test-bin", "host", "short-host", "wide-host", "nethost", "data", "probe", "output"]:
        parser.add_argument("--" + key, type=lambda s: Path(s).resolve(), required=True)
    args = parser.parse_args()
    image = args.probe.read_bytes()
    if args.probe.name != PROBE or hashlib.sha256(image).hexdigest() != PROBE_SHA:
        raise ValueError("Expected the pinned, unchanged shared ADS probe DLL")
    for path in [args.test_bin, args.host, args.short_host, args.wide_host, args.nethost,
                 args.data / "schema" / "schema.json", args.data / "world" / "items.json"]:
        if not path.is_file():
            raise FileNotFoundError(path)
    if len({hash_file(x) for x in [args.host, args.short_host, args.wide_host]}) != 3:
        raise ValueError("Current and compatibility Host products must be distinct")
    args.output.mkdir()
    cases = [
        ("sealed-empty", args.host, None, 0),
        ("sealed-refused", args.host, "AdsIdleProbe", 0),
        ("old-short-empty", args.short_host, None, 2),
        ("old-wide-empty", args.wide_host, None, 2),
        ("live-idle", args.host, "AdsIdleProbe", 2),
        ("live-subscribed", args.host, "AdsTraceProbe", 2),
    ]
    rows = [run_case(args, image, *case) for case in cases]
    receipt = {"cases": rows, "test_bin_sha": hash_file(args.test_bin),
               "nethost_sha": hash_file(args.nethost), "probe_sha": PROBE_SHA}
    (args.output / "summary.json").write_text(json.dumps(receipt, indent=2), encoding="utf-8")
    print(json.dumps(receipt))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        sys.exit(str(error))
