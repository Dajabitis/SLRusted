"""Makes the server's whole `data` folder from a dedicated server that steamcmd downloaded.

Runs schema-extract and every extractor the server needs, in a new folder next to the old one, and
puts it in place only when nothing is missing. The old folder stays if anything fails.

Usage: python -I make_data.py <game dir> <data dir> <schema-extract program>
"""

from __future__ import annotations

import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

# The build the extractors and the server were checked with, see batch_extract.VERSION and BUILD.
VERSION = "15.0.0-public-beta-2"
BUILD = 27538155
APP = 996560

EXTRACT = Path(__file__).resolve().parent / "extract.py"
# The run without a target leaves these two out.
TARGETS = ([], ["lockers"], ["seasonal"])
WORLD = ("cassie", "chopper", "colliders", "disguises", "elevators", "identities", "items", "locker_anim",
         "mapgen", "roles", "seasonal", "server_roles", "world_manifest")


def installed_build(game: Path) -> int | None:
    manifest = game / "steamapps" / f"appmanifest_{APP}.acf"
    try:
        found = re.search(r'"buildid"\s+"(\d+)"', manifest.read_text(encoding="utf-8"))
    except OSError:
        return None
    return int(found[1]) if found else None


def check_build(build: int | None) -> None:
    if build != BUILD:
        raise SystemExit(
            f"This slrusted supports SCP:SL {VERSION} (Steam build {BUILD}), but Steam gave build "
            f"{build or 'unknown'}. Upload an slrusted package made for that version."
        )


def missing(data: Path) -> list[str]:
    """The files of a finished `data` folder that are not there or are not whole JSON."""
    bad = []
    for name in ["schema/schema.json", *(f"world/{name}.json" for name in WORLD)]:
        try:
            json.loads((data / name).read_text(encoding="utf-8"))
        except (OSError, ValueError):
            bad.append(name)
    return bad


def run(title: str, command: list[str], env: dict[str, str]) -> None:
    print(f"{title}...", flush=True)
    started = time.monotonic()
    result = subprocess.run(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    if result.returncode == -signal.SIGKILL:
        raise SystemExit(f"{title} was stopped, most likely because the server has too little memory")
    if result.returncode != 0:
        print(result.stdout.decode(errors="replace")[-3000:], file=sys.stderr)
        raise SystemExit(f"{title} failed ({result.returncode})")
    print(f"  done in {time.monotonic() - started:.0f} s", flush=True)


def replace(new: Path, data: Path) -> None:
    """Swaps `schema` and `world`; anything else in `data`, such as its cache, stays."""
    data.mkdir(parents=True, exist_ok=True)
    for name in ("schema", "world"):
        old = data / f"{name}.old"
        shutil.rmtree(old, ignore_errors=True)
        if (data / name).exists():
            (data / name).rename(old)
        (new / name).rename(data / name)
        shutil.rmtree(old, ignore_errors=True)
    shutil.rmtree(new)


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__.strip().splitlines()[-1], file=sys.stderr)
        return 2
    game, data = Path(sys.argv[1]), Path(sys.argv[2]).absolute()
    check_build(installed_build(game))
    content = game / "SCPSL_Data"
    new = data.with_name(data.name + ".new")
    shutil.rmtree(new, ignore_errors=True)
    schema = new / "schema" / "schema.json"
    schema.parent.mkdir(parents=True)
    env = {**os.environ, "SL_SCHEMA": str(schema)}
    run("Reading the game's code", [sys.argv[3], str(content / "Managed"), str(schema)], env)
    for target in TARGETS:
        title = f"Reading {target[0]}" if target else "Reading the map, items and roles (takes a few minutes)"
        run(title, [sys.executable, "-I", str(EXTRACT), str(content), str(new / "world"), *target], env)
    if bad := missing(new):
        raise SystemExit(f"The game's data is not complete, missing: {', '.join(bad)}")
    replace(new, data)
    print(f"The data folder is ready: {data}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
