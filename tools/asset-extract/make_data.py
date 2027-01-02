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
from typing import NoReturn

# The build the extractors and the server were checked with, see batch_extract.VERSION and BUILD.
VERSION = "15.0.0-public-beta-2"
BUILD = 27538155
APP = 996560
# Raise it when the extractors write something the server did not get before. Older data is then made
# anew with the next Reinstall, and the server says so at start. `data_version.rs` has the same number.
# 1 is all data from before there was a number.
DATA = 2

EXTRACT = Path(__file__).resolve().parent / "extract.py"
ARRIVAL = EXTRACT.with_name("chaoscar_arrival.py")
# The run without a target leaves these two out.
TARGETS = (
    ("Reading the map, items and roles, this takes a few minutes", []),
    ("Reading lockers", ["lockers"]),
    ("Reading the seasonal items", ["seasonal"]),
)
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
        fail(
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


def note_version(data: Path) -> None:
    (data / "world" / "version.json").write_text(json.dumps({"build": BUILD, "data": DATA}) + "\n", encoding="utf-8")


def log(text: str, level: str = "INFO") -> None:
    print(f"{time.strftime('%H:%M:%S')} {level:<5} [Data] {text}", flush=True)


class Progress:
    """Runs the extractors and logs each file as soon as it is there."""

    def __init__(self, env: dict[str, str]) -> None:
        self.env = env
        self.files = 0
        self.last = time.monotonic()

    def file(self, line: str) -> None:
        """`roles.json         45 human roles`; the other lines are for whoever works on the extractor."""
        name, _, about = line.partition(" ")
        if name.removesuffix(".json") not in (*WORLD, "schema") or not name.endswith(".json"):
            return
        now = time.monotonic()
        self.files += 1
        log(f"{self.files:>2}/{len(WORLD) + 1} {name:<20} {now - self.last:3.0f} s  {about.strip()}")
        self.last = now

    def run(self, title: str, command: list[str]) -> None:
        log(title)
        lines = []
        with subprocess.Popen(command, env=self.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              encoding="utf-8", errors="replace") as process:
            for line in process.stdout:
                lines.append(line.rstrip())
                self.file(lines[-1])
        if process.returncode == 0:
            return
        for line in lines[-40:]:
            log(line, "ERROR")
        if process.returncode == -signal.SIGKILL:
            fail("Stopped, most likely because the server has too little memory. It needs about 1 GB for this.")
        fail(f"{title}: failed with code {process.returncode}")


def fail(text: str) -> NoReturn:
    log(text, "ERROR")
    raise SystemExit(1)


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
    started = time.monotonic()
    check_build(installed_build(game))
    log(f"SCP:SL {VERSION}, Steam build {BUILD}")
    content = game / "SCPSL_Data"
    new = data.with_name(data.name + ".new")
    shutil.rmtree(new, ignore_errors=True)
    schema = new / "schema" / "schema.json"
    schema.parent.mkdir(parents=True)
    env = {**os.environ, "SL_SCHEMA": str(schema)}
    progress = Progress(env)
    progress.run("Reading the game's code", [sys.argv[3], str(content / "Managed"), str(schema)])
    progress.file("schema.json messages, objects and enums")
    for title, target in TARGETS:
        # -u: the lines come one by one, not all at the end.
        extract = [sys.executable, "-u", "-I", str(EXTRACT), str(content), str(new / "world"), *target]
        progress.run(title, extract)
    # Not in WORLD: the server works without it, so data that was made before is still whole.
    progress.run("Reading the arrival of the Chaos car",
                 [sys.executable, "-I", str(ARRIVAL), str(content), str(new / "world" / "chaoscar-arrival.json")])
    if bad := missing(new):
        fail(f"The game's data is not complete, missing: {', '.join(bad)}")
    note_version(new)
    replace(new, data)
    size = sum(file.stat().st_size for name in ("schema", "world") for file in (data / name).rglob("*") if file.is_file())
    log(f"Done in {time.monotonic() - started:.0f} s, {size / 1024 / 1024:.0f} MB in {data}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
