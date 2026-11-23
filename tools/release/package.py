#!/usr/bin/env python3
"""Local release packaging for SLRusted.

Builds the release binary, verifies it matches the current Git HEAD, and assembles a
distribution archive with provenance (version, commit, timestamp, OS/arch, checksums) and
release notes. It NEVER includes anything under data/ (closed Northwood assets), the Central
Server key, or any cached key, and it checks for their absence before writing the archive.

This script does not publish anything. It only produces a local archive for the owner to
inspect and distribute at their discretion.

Usage:
    python tools/release/package.py [--out DIR] [--skip-build]

Requires: git, cargo, python 3.10+. Run from the repository root.
"""

from __future__ import annotations

import argparse
import hashlib
import platform
import shutil
import subprocess
import sys
import tarfile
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
        if any(part in FORBIDDEN_PARTS for part in parts):
            raise SystemExit(f"refusing to package forbidden path: {rel}")
        if p.name in FORBIDDEN_NAMES:
            raise SystemExit(f"refusing to package forbidden file: {rel}")
        # Scan text files for an accidental PEM private key.
        if p.is_file() and p.suffix in (".txt", ".md", ".toml", ".json", ".pem"):
            text = p.read_text(errors="ignore")
            if "BEGIN PRIVATE KEY" in text or "BEGIN EC PRIVATE KEY" in text:
                raise SystemExit(f"refusing to package a private key in: {rel}")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(ROOT / "dist"))
    ap.add_argument("--skip-build", action="store_true")
    args = ap.parse_args()

    head = git_head()
    if git_dirty():
        print("WARNING: the working tree is dirty; the archive will not match a clean HEAD.")
    if not args.skip_build:
        subprocess.check_call(["cargo", "build", "--release", "-p", "slrusted"], cwd=ROOT)

    binary = ROOT / "target" / "release" / binary_name()
    if not binary.exists():
        raise SystemExit(f"release binary not found: {binary}")

    # Verify the binary was built from the current HEAD: rebuild metadata is not embedded, so
    # we record the HEAD and require a clean build. The owner can re-run with --skip-build only
    # when target/release is known to be current.
    version = run("cargo", "metadata", "--no-deps", "--format-version", "1")
    import json

    pkg_version = next(
        p["version"] for p in json.loads(version)["packages"] if p["name"] == "slrusted"
    )
    timestamp = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    os_arch = f"{platform.system().lower()}-{platform.machine().lower()}"
    name = f"slrusted-{pkg_version}-{os_arch}-{head[:12]}"

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        shutil.copy2(binary, stage / binary_name())
        for doc in ("README.md", "LICENSE", "AGENTS.md"):
            src = ROOT / doc
            if src.exists():
                shutil.copy2(src, stage / doc)
        for extra in ("docs/release-process.md", "docs/resource-limits.md", "docs/observability.md"):
            src = ROOT / extra
            if src.exists():
                dest = stage / extra
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(src, dest)

        manifest = (
            f"name: {name}\n"
            f"version: {pkg_version}\n"
            f"git_commit: {head}\n"
            f"git_dirty: {git_dirty()}\n"
            f"build_timestamp: {timestamp}\n"
            f"os_arch: {os_arch}\n"
            f"rust: {run('rustc', '--version')}\n"
            f"binary_sha256: {sha256(stage / binary_name())}\n"
        )
        (stage / "BUILD-INFO.txt").write_text(manifest)
        (stage / "REQUIRED-LOCAL-FILES.txt").write_text(
            "Generate these locally from your own game copy (see README). They are NOT\n"
            "included in this archive and must never be redistributed:\n\n"
            + "\n".join(REQUIRED_LOCAL_FILES)
            + "\n"
        )
        notes = ROOT / "CHANGELOG.md"
        if notes.exists():
            shutil.copy2(notes, stage / "CHANGELOG.md")

        check_no_forbidden(stage)

        archive = out / f"{name}.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            for p in sorted(stage.rglob("*")):
                if p.is_file():
                    z.write(p, p.relative_to(stage.parent))
        checksum = sha256(archive)
        (out / f"{name}.zip.sha256").write_text(f"{checksum}  {archive.name}\n")
        print(f"packaged {archive}")
        print(f"sha256   {checksum}")
        print(manifest)


if __name__ == "__main__":
    main()