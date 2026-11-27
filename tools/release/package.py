#!/usr/bin/env python3
"""Local release packaging for SLRusted.

Builds or reuses a release binary and assembles a distribution archive with source and
binary metadata. A reused binary is explicitly unverified. It NEVER includes data/ (closed
Northwood assets), the Central
Server key, or any cached key, and it checks for their absence before writing the archive.

This script does not publish anything. It only produces a local archive for the owner to
inspect and distribute at their discretion.

Usage:
    python -I tools/release/package.py [--out DIR] [--skip-build]

Requires: git, cargo, python 3.10+. Run from the repository root.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import zipfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Files that must never enter a release archive (closed assets, secrets, local config).
FORBIDDEN_PARTS = ("data", "AppData", "slrusted.toml")
FORBIDDEN_NAMES = (
    "central_token_key.json",
    "schema.json",  # contains the Central Server master key
    "items.json",
    "identities.json",
    "colliders.json",
    "mapgen.json",
    "roles.json",
    "hitbox_poses.json",
)
# Required user-generated files, listed in the archive's README so the owner knows what to
# generate locally (they are NOT shipped).
REQUIRED_LOCAL_FILES = [
    "data/schema/schema.json",
    "data/world/identities.json",
    "data/world/mapgen.json",
    "data/world/colliders.json",
    "data/world/items.json",
    "data/world/roles.json",
    "data/world/elevators.json",
]


def run(*args: str) -> str:
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def git_head() -> str:
    return run("git", "rev-parse", "HEAD")


def git_dirty() -> bool:
    return bool(run("git", "status", "--porcelain"))


def require_clean_source(head: str) -> None:
    if git_dirty():
        raise SystemExit("refusing to package an uncommitted or untracked working tree")
    if git_head() != head:
        raise SystemExit("refusing to package: Git HEAD changed during the build")


def validate_output(path: Path) -> Path:
    output = path.resolve()
    if any(part.casefold() == "data" for part in output.parts):
        raise SystemExit("refusing to write a release inside a data directory")
    return output


def source_epoch() -> int:
    raw = os.environ.get("SOURCE_DATE_EPOCH")
    if raw is None:
        raw = run("git", "show", "-s", "--format=%ct", "HEAD")
    try:
        epoch = int(raw)
        date = datetime.fromtimestamp(epoch, timezone.utc)
    except (ValueError, OverflowError, OSError) as error:
        raise SystemExit("invalid SOURCE_DATE_EPOCH or Git commit timestamp") from error
    if not 1980 <= date.year <= 2107:
        raise SystemExit("source timestamp is outside the ZIP date range (1980–2107)")
    return epoch


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def binary_name() -> str:
    return "slrusted.exe" if platform.system() == "Windows" else "slrusted"


def check_no_forbidden(stage: Path) -> None:
    for p in stage.rglob("*"):
        rel = p.relative_to(stage)
        parts = rel.parts
        if p.is_symlink():
            raise SystemExit(f"refusing to package a symbolic link: {rel}")
        if any(part.casefold() in {name.casefold() for name in FORBIDDEN_PARTS} for part in parts):
            raise SystemExit(f"refusing to package forbidden path: {rel}")
        if p.name.casefold() in {name.casefold() for name in FORBIDDEN_NAMES}:
            raise SystemExit(f"refusing to package forbidden file: {rel}")
        # Scan text files for an accidental PEM private key.
        if p.is_file() and p.suffix.casefold() in (".txt", ".md", ".toml", ".json", ".pem"):
            text = p.read_text(errors="ignore")
            if "BEGIN PRIVATE KEY" in text or "BEGIN EC PRIVATE KEY" in text:
                raise SystemExit(f"refusing to package a private key in: {rel}")


def write_archive(stage: Path, archive: Path, epoch: int) -> None:
    """Write stable entry order, timestamps and permissions; never overwrite an artifact."""
    date = datetime.fromtimestamp(epoch, timezone.utc)
    if not 1980 <= date.year <= 2107:
        raise SystemExit("source timestamp is outside the ZIP date range (1980–2107)")
    check_no_forbidden(stage)
    if archive.resolve().is_relative_to(stage.resolve()):
        raise SystemExit("refusing to write an archive inside its own staging directory")
    if archive.exists() or archive.is_symlink():
        raise SystemExit(f"refusing to overwrite existing archive: {archive}")
    timestamp = (date.year, date.month, date.day, date.hour, date.minute, date.second)
    with archive.open("xb") as output:
        with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
            for p in sorted(stage.rglob("*")):
                if not p.is_file():
                    continue
                info = zipfile.ZipInfo(p.relative_to(stage.parent).as_posix(), timestamp)
                info.create_system = 3
                mode = 0o755 if p.name in ("slrusted", "slrusted.exe") else 0o644
                info.external_attr = (0o100000 | mode) << 16
                z.writestr(info, p.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(ROOT / "dist"))
    ap.add_argument("--skip-build", action="store_true")
    args = ap.parse_args()

    head = git_head()
    require_clean_source(head)
    epoch = source_epoch()
    out = validate_output(Path(args.out))
    if not args.skip_build:
        subprocess.check_call(["cargo", "build", "--locked", "--release", "-p", "slrusted"], cwd=ROOT)
    require_clean_source(head)

    binary = ROOT / "target" / "release" / binary_name()
    if not binary.exists():
        raise SystemExit(f"release binary not found: {binary}")

    # Rust binaries do not embed source provenance here; reusing one cannot establish its origin.
    version = run("cargo", "metadata", "--no-deps", "--format-version", "1")
    import json

    pkg_version = next(
        p["version"] for p in json.loads(version)["packages"] if p["name"] == "slrusted"
    )
    timestamp = datetime.fromtimestamp(epoch, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    os_arch = f"{platform.system().lower()}-{platform.machine().lower()}"
    name = f"slrusted-{pkg_version}-{os_arch}-{head[:12]}"

    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        shutil.copy2(binary, stage / binary_name())
        for doc in ("README.md", "LICENSE", "AGENTS.md"):
            src = ROOT / doc
            if src.exists():
                if src.is_symlink():
                    raise SystemExit(f"refusing to stage a symbolic link: {src}")
                shutil.copy2(src, stage / doc)
        for extra in ("docs/release-process.md", "docs/resource-limits.md", "docs/observability.md"):
            src = ROOT / extra
            if src.exists():
                if src.is_symlink():
                    raise SystemExit(f"refusing to stage a symbolic link: {src}")
                dest = stage / extra
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(src, dest)

        manifest = (
            f"name: {name}\n"
            f"version: {pkg_version}\n"
            f"git_commit: {head}\n"
            f"git_dirty: false\n"
            f"source_date_utc: {timestamp}\n"
            f"build_method: {'existing_binary_unverified' if args.skip_build else 'cargo_build_locked'}\n"
            f"os_arch: {os_arch}\n"
            f"rust: {run('rustc', '--version')}\n"
            f"binary_sha256: {sha256(stage / binary_name())}\n"
        )
        (stage / "BUILD-INFO.txt").write_text(manifest, encoding="utf-8", newline="\n")
        (stage / "REQUIRED-LOCAL-FILES.txt").write_text(
            "Generate these locally from your own game copy (see README). They are NOT\n"
            "included in this archive and must never be redistributed:\n\n"
            + "\n".join(REQUIRED_LOCAL_FILES)
            + "\n", encoding="utf-8", newline="\n"
        )
        notes = ROOT / "CHANGELOG.md"
        if notes.exists():
            if notes.is_symlink():
                raise SystemExit(f"refusing to stage a symbolic link: {notes}")
            shutil.copy2(notes, stage / "CHANGELOG.md")

        require_clean_source(head)

        archive = out / f"{name}.zip"
        checksum_path = out / f"{name}.zip.sha256"
        if checksum_path.exists() or checksum_path.is_symlink():
            raise SystemExit(f"refusing to overwrite existing checksum: {checksum_path}")
        write_archive(stage, archive, epoch)
        checksum = sha256(archive)
        with checksum_path.open("x", encoding="utf-8", newline="\n") as f:
            f.write(f"{checksum}  {archive.name}\n")
        print(f"packaged {archive}")
        print(f"sha256   {checksum}")
        print(manifest)


if __name__ == "__main__":
    main()
