"""Explicit, locally supplied fixture contract for a data-backed release smoke.

This validates byte identity against a caller's pinned profile; it does not
establish ownership, independently admit a game dataset, or certify parity.
"""

import json
import os
import re
import shutil
import stat
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

from package import sha256


@dataclass(frozen=True)
class SmokeProfile:
    game_version: str
    game_build: int
    seed: int
    rooms: int
    map_objects: int
    receipt_sha256: str
    files: dict
    independent_pair_admission: bool


def require(condition: bool, message: str) -> None:
    if not condition:
        raise SystemExit(f"smoke profile: {message}")


def read_json(path: Path) -> dict:
    def unique_pairs(pairs):
        value = {}
        for key, item in pairs:
            require(key not in value, f"duplicate key in {path.name}: {key}")
            value[key] = item
        return value

    try:
        value = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_pairs)
    except (OSError, UnicodeError, ValueError) as error:
        raise SystemExit(f"smoke profile: invalid JSON {path.name}: {error}") from error
    require(isinstance(value, dict), f"expected JSON object in {path.name}")
    return value


def is_digest(value) -> bool:
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def is_int(value, minimum=1, maximum=None) -> bool:
    return type(value) is int and value >= minimum and (maximum is None or value <= maximum)


def check_regular(path: Path, *, directory: bool = False) -> None:
    try:
        metadata = path.lstat()
    except OSError as error:
        raise SystemExit(f"smoke profile: missing input {path.name}") from error
    reparse = getattr(metadata, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0)
    expected = stat.S_ISDIR(metadata.st_mode) if directory else stat.S_ISREG(metadata.st_mode)
    require(expected and not reparse, f"not a regular {'directory' if directory else 'file'}: {path.name}")


def inventory(data: Path) -> dict:
    def scan_error(error):
        raise SystemExit(f"smoke profile: unable to inspect data inventory: {error}") from error

    result = {}
    for folder in ("schema", "world"):
        base = data / folder
        check_regular(base, directory=True)
        for parent, directories, files in os.walk(base, followlinks=False, onerror=scan_error):
            for name in directories:
                check_regular(Path(parent) / name, directory=True)
            for name in files:
                path = Path(parent) / name
                check_regular(path)
                relative = path.relative_to(data).as_posix()
                require(relative.casefold() not in result, f"case-colliding input {relative}")
                result[relative.casefold()] = (relative, {"size": path.stat().st_size, "sha256": sha256(path)})
    return dict(result.values())


def check_file_map(files, name: str) -> None:
    require(isinstance(files, dict) and files, f"{name} must enumerate files")
    for relative, meta in files.items():
        parts = PurePosixPath(relative).parts
        require(len(parts) >= 2 and parts[0] in ("schema", "world")
                and relative == "/".join(parts)
                and all(part not in (".", "..") and re.fullmatch(r"[A-Za-z0-9._+-]+", part) for part in parts),
                f"invalid {name} path")
        require(isinstance(meta, dict) and set(meta) == {"size", "sha256"}
                and is_int(meta["size"], 0) and is_digest(meta["sha256"]), f"invalid {name} metadata for {relative}")


def load_profile(path: Path, data: Path) -> SmokeProfile:
    profile = read_json(path)
    required = {"game_version", "game_build", "seed", "rooms", "map_objects", "data_receipt_sha256", "files"}
    require(set(profile) == required, "profile must contain exactly game_version, game_build, seed, rooms, map_objects, data_receipt_sha256, files")
    require(isinstance(profile["game_version"], str) and profile["game_version"].strip() == profile["game_version"]
            and 0 < len(profile["game_version"]) <= 128 and profile["game_version"].isprintable(), "invalid game_version")
    require(is_int(profile["game_build"]), "invalid game_build")
    require(is_int(profile["seed"], 1, (1 << 31) - 1), "seed must be a positive deterministic i32")
    require(is_int(profile["rooms"]) and is_int(profile["map_objects"], 0), "invalid expected facility counts")
    require(is_digest(profile["data_receipt_sha256"]), "invalid data receipt SHA-256")
    files = profile["files"]
    check_file_map(files, "profile files")
    require({"schema/schema.json", "world/identities.json", "world/mapgen.json"} <= files.keys(),
            "required world/schema inputs not pinned")
    receipt_path = data / "local-receipt.json"
    check_regular(receipt_path)
    require(sha256(receipt_path) == profile["data_receipt_sha256"], "data receipt digest differs")
    receipt = read_json(receipt_path)
    require(type(receipt.get("build")) is int and receipt["build"] == profile["game_build"], "data receipt build differs")
    require(type(receipt.get("independent_pair_admission")) is bool, "data receipt must state independent_pair_admission")
    receipt_files = receipt.get("files")
    check_file_map(receipt_files, "receipt files")
    require(all(files.get(name) == meta for name, meta in receipt_files.items()), "profile conflicts with pinned receipt files")
    require(inventory(data) == files, "copied world/schema inventory differs from the profile")
    return SmokeProfile(profile["game_version"], profile["game_build"], profile["seed"], profile["rooms"],
                        profile["map_objects"], profile["data_receipt_sha256"], files, receipt["independent_pair_admission"])


def copy_data(data: Path, destination: Path, profile: SmokeProfile) -> None:
    for relative in profile.files:
        source = data / relative
        check_regular(source)
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    # The actual staged bytes must match too, including every extra file.
    require(inventory(destination) == profile.files, "staged world/schema inventory differs from the profile")


def check_facility(transcript: list[str], profile: SmokeProfile) -> None:
    seeds = [int(match.group(1)) for line in transcript
             if (match := re.search(r"\bmap seed (-?\d+)\s*$", line))]
    counts = [(int(match.group(1)), int(match.group(2))) for line in transcript
              if (match := re.search(r"\bgenerated (\d+) rooms, spawned (\d+) map objects\s*$", line))]
    require(seeds == [profile.seed], "archive server did not use the expected deterministic seed")
    require(counts == [(profile.rooms, profile.map_objects)], "archive server did not load the expected facility counts")
