#!/usr/bin/env python3
"""Verify an SLForge SDK or Developer Tools kit archive (docs/UNIFIED-BUILD.md §7).

Checks the manifest, SHA256SUMS.txt, every file digest, the allow/deny rules and
the absence of lab/benchmark/data content. Exits non-zero on the first failure.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import zipfile
from pathlib import Path

FORBIDDEN_SEGMENTS = {"data", "appdata", "benchmarks", "experiments", "fixtures", "tests", ".git"}
FORBIDDEN_PREFIXES = ("slforge/lab/", "slforge/bench/")
PRIVATE_KEY = re.compile(rb"-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----")
TEXT_SUFFIXES = {".txt", ".md", ".json", ".cs", ".toml", ".py", ".targets", ".xml"}


def fail(message: str) -> None:
    raise SystemExit(f"FAIL: {message}")


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def verify(archive: Path) -> None:
    if not archive.is_file():
        fail(f"archive not found: {archive}")
    with zipfile.ZipFile(archive) as bundle:
        names = bundle.namelist()
        if not names:
            fail("archive is empty")
        if any(name.endswith("/") for name in names):
            fail("archive contains directory entries; only files are expected")
        if any(name.startswith("/") or ".." in Path(name).parts for name in names):
            fail("archive contains an unsafe path")
        roots = {Path(name).parts[0] for name in names}
        if len(roots) != 1:
            fail(f"archive must have one top-level directory, found {sorted(roots)}")
        root = roots.pop()
        files = {Path(name).relative_to(root).as_posix(): bundle.read(name) for name in names}

    manifest_name = "sdk-manifest.json" if "sdk-manifest.json" in files else "devtools-manifest.json"
    if manifest_name not in files:
        fail("sdk-manifest.json or devtools-manifest.json is missing")
    manifest = json.loads(files[manifest_name].decode("utf-8"))
    kind = manifest.get("kit")
    if manifest_name == "sdk-manifest.json" and kind != "sdk":
        fail(f"manifest kit is {kind!r}, expected 'sdk'")
    if manifest_name == "devtools-manifest.json" and kind != "devtools":
        fail(f"manifest kit is {kind!r}, expected 'devtools'")
    if manifest.get("sdkApiVersion") != 2:
        fail(f"unexpected sdkApiVersion: {manifest.get('sdkApiVersion')!r}")
    if manifest.get("sdkAssemblyVersion") != "2.0.0":
        fail(f"unexpected sdkAssemblyVersion: {manifest.get('sdkAssemblyVersion')!r}")
    commit = manifest.get("gitCommit", "")
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        fail(f"manifest gitCommit is not a full SHA-1: {commit!r}")
    if manifest.get("gitDirty"):
        fail("manifest records a dirty Git working tree")
    if not manifest.get("productVersion"):
        fail("manifest productVersion is missing")

    listed = {item["path"]: item for item in manifest.get("files", [])}
    payload = {name: data for name, data in files.items() if name not in (manifest_name, "SHA256SUMS.txt")}
    if set(listed) != set(payload):
        missing = sorted(set(payload) - set(listed))[:5]
        extra = sorted(set(listed) - set(payload))[:5]
        fail(f"manifest file list differs from archive (unlisted={missing}, absent={extra})")
    for name, item in listed.items():
        data = payload[name]
        if item.get("size") != len(data):
            fail(f"size mismatch for {name}")
        if item.get("sha256") != sha256(data):
            fail(f"sha256 mismatch for {name}")

    if "SHA256SUMS.txt" not in files:
        fail("SHA256SUMS.txt is missing")
    sums: dict[str, str] = {}
    for line in files["SHA256SUMS.txt"].decode("utf-8").splitlines():
        if not line.strip():
            continue
        digest, _, name = line.partition("  ")
        if not re.fullmatch(r"[0-9a-f]{64}", digest) or not name:
            fail(f"malformed SHA256SUMS line: {line!r}")
        sums[name] = digest
    expected_sums = {name: sha256(data) for name, data in files.items() if name != "SHA256SUMS.txt"}
    if sums != expected_sums:
        fail("SHA256SUMS.txt does not match the archive contents")

    for name, data in files.items():
        parts = [part.casefold() for part in Path(name).parts]
        if set(parts) & FORBIDDEN_SEGMENTS:
            fail(f"forbidden path in archive: {name}")
        if any(name.casefold().startswith(prefix) for prefix in FORBIDDEN_PREFIXES):
            fail(f"forbidden lab/benchmark path in archive: {name}")
        if Path(name).suffix.casefold() in TEXT_SUFFIXES and PRIVATE_KEY.search(data):
            fail(f"private key material in {name}")
        if Path(name).name.casefold() in {"data", "central_token_key.json"}:
            fail(f"forbidden file in archive: {name}")

    if kind == "sdk":
        required = [
            "csharp/SLForge.SDK.dll",
            "csharp/SLForge.SDK.xml",
            "csharp/SLForge.Counter.dll",
        ]
        for name in required:
            if name not in files:
                fail(f"SDK kit is missing {name}")
        if not any(name.startswith("csharp/analyzers/") and name.endswith(".dll") for name in files):
            fail("SDK kit is missing analyzers")
    else:
        required = [
            "tools/slforge-cli/slforge.py",
            "templates/plugins",
            "manifest-tool/SLForge.ManifestTool.dll",
            "manifest-tool/SLForge.PluginManifest.targets",
            "tools/slforge-inspector/inspector.py",
            "tools/slforge-nextgen/validate_contracts.py",
        ]
        for name in required:
            if name == "templates/plugins":
                if not any(item.startswith(name + "/") for item in files):
                    fail("DevTools kit is missing templates/plugins")
            elif name not in files:
                fail(f"DevTools kit is missing {name}")
        if not any(name.startswith("tools/slforge-inventory/SLForge.Inventory.") for name in files):
            fail("DevTools kit is missing the inventory tool")

    print(
        f"PASS: {archive.name} ({kind}, product {manifest['productVersion']}, "
        f"commit {commit[:12]}, {len(files)} files)"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Verify SLForge SDK / Developer Tools kits.")
    parser.add_argument("archives", type=Path, nargs="+")
    args = parser.parse_args(argv)
    for archive in args.archives:
        try:
            verify(archive)
        except SystemExit as error:
            if str(error).startswith("FAIL:"):
                print(f"{archive.name}: {error}", file=sys.stderr)
                return 1
            raise
    return 0


if __name__ == "__main__":
    sys.exit(main())
