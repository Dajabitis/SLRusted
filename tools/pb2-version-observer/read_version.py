"""Read the opt-in public-version marker in a private stock log, without echoing other lines."""
import argparse
import hashlib
import json
import re
import sys
import uuid

MARK = b"SLRUSTED_PB2_PUBLIC_VERSION_V1 "
LABEL = b"15.0.0-public-beta-2-78f82a89"
VERSIONING = {"windows": b"92f0a68b-79b9-47b6-abec-f48465ad9158",
              "linux": b"f0e0f183-baa8-480c-a9a8-beef054553d5"}
LABAPI = b"6581733d-ea82-4e93-a4d3-9b7e9255341c"


def nonzero(value):
    parsed = uuid.UUID(value)
    if not parsed.int or str(parsed) != value:
        raise ValueError("expected canonical, nonzero UUID")
    return value.encode("ascii")


def observe(lines, run, observer, platform):
    run, observer = nonzero(run), nonzero(observer)
    versioning = VERSIONING[platform]
    header = MARK + b"run=" + run + b" observer=" + observer + b" versioning=" + versioning + b" labapi=" + LABAPI + b" label=" + LABEL
    byte = rb"(0|[1-9][0-9]{0,2})"
    pattern = re.compile(re.escape(header) + rb" major=" + byte + rb" minor=" + byte + rb" revision=" + byte)
    digest = hashlib.sha256()
    found = None
    for line in lines:
        digest.update(line)
        if MARK not in line:
            continue
        _, _, rest = line.partition(MARK)
        if found is not None or not (m := pattern.fullmatch(MARK + rest.rstrip(b"\r\n"))):
            raise ValueError("duplicate or mismatched public-version marker; require a fresh single-session log")
        found = [int(x) for x in m.groups()]
        if any(x > 255 for x in found):
            raise ValueError("numeric version exceeds u8")
    if found is None:
        raise ValueError("public-version marker absent")
    return dict(observation="public-version-only", run=run.decode(), observer_mvid=observer.decode(),
                stock_platform=platform, versioning_mvid=versioning.decode(), labapi_mvid=LABAPI.decode(), build_label=LABEL.decode(),
                major=found[0], minor=found[1], revision=found[2], game_version=".".join(map(str, found)),
                stock_log_sha256=digest.hexdigest())


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("log")
    p.add_argument("--run", required=True)
    p.add_argument("--observer", required=True)
    p.add_argument("--platform", required=True, choices=VERSIONING)
    a = p.parse_args()
    try:
        with open(a.log, "rb") as f:
            print(json.dumps(observe(f, a.run, a.observer, a.platform), sort_keys=True))
    except (OSError, ValueError) as e:
        sys.exit(f"NOT ADMITTED: {e}")
