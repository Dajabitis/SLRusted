#!/usr/bin/env python3
"""Assemble a clean, loopback-only SLRusted install for the SLForge E2E.

Inputs are release artifacts only:
  --server-binary   slrusted / slrusted.exe from the integration build
  --slforge-build   Agent4-style build output with host/, nethost/, sdk/
  --world-data      existing 15.0 world data directory (referenced, not copied)

The resulting install uses the default app-local SLForge configuration
<AppData>/SLForge/slforge.toml, the default plugin roots and no [slforge]
section in slrusted.toml. It contains no plugins until e2e_plugin.py installs
the one under test.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
from pathlib import Path


def fail(message: str) -> None:
    raise SystemExit(f"FAIL: {message}")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def copy_tree(source: Path, destination: Path) -> None:
    for item in sorted(source.rglob("*")):
        if item.is_dir():
            continue
        target = destination / item.relative_to(source)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(item, target)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Assemble a clean SLRusted install for SLForge E2E.")
    parser.add_argument("--server-binary", type=Path, required=True)
    parser.add_argument("--slforge-build", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--rid", choices=("win-x64", "linux-x64"), required=True)
    parser.add_argument("--port", type=int, default=7777)
    parser.add_argument("--world-data", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=1981220)
    args = parser.parse_args(argv)

    server = args.server_binary.resolve()
    build = args.slforge_build.resolve()
    out = args.out.resolve()
    if not server.is_file():
        fail(f"server binary not found: {server}")
    if out.exists():
        fail(f"output directory already exists: {out}")
    if not args.world_data.is_dir():
        fail(f"world data not found: {args.world_data}")
    host_dir = build / "host"
    nethost_dir = build / "nethost"
    for directory in (host_dir, nethost_dir):
        if not directory.is_dir():
            fail(f"missing SLForge build output: {directory}")
    host_candidates = sorted(host_dir.glob("SLForge.Host*.dll"))
    if not host_candidates:
        fail(f"no SLForge host assembly in {host_dir}")
    host_assembly = host_candidates[0]
    nethost_name = "nethost.dll" if args.rid == "win-x64" else "libnethost.so"
    if not (nethost_dir / nethost_name).is_file():
        fail(f"missing {nethost_name} in {nethost_dir}")

    out.mkdir(parents=True)
    shutil.copyfile(server, out / server.name)
    (out / "AppData").mkdir()
    slforge_root = out / "AppData" / "SLForge"
    (slforge_root / "runtime").mkdir(parents=True)
    copy_tree(host_dir, slforge_root / "runtime" / "host")
    copy_tree(nethost_dir, slforge_root / "runtime")
    (slforge_root / "slforge.toml").write_text(
        "enabled = true\n"
        f'host = "runtime/host/{host_assembly.name}"\n'
        f'nethost = "runtime/{nethost_name}"\n',
        encoding="utf-8",
        newline="\n",
    )
    (out / "slrusted.toml").write_text(
        "[network]\n"
        'bind = "127.0.0.1"\n'
        f"port = {args.port}\n"
        "online = false\n"
        "slots = 4\n"
        "[central_server]\n"
        "listing = false\n"
        "refresh_keys = false\n"
        "[metrics]\n"
        "enabled = false\n"
        'prometheus_bind = ""\n'
        "[runtime]\n"
        'mode = "sequential"\n'
        "[world]\n"
        f'data = "{args.world_data}"\n'
        f"seed = {args.seed}\n",
        encoding="utf-8",
        newline="\n",
    )
    provenance = {
        "rid": args.rid,
        "port": args.port,
        "server_binary": str(server),
        "server_binary_sha256": sha256(server),
        "slforge_build": str(build),
        "host_assembly": host_assembly.name,
        "host_sha256": sha256(host_assembly),
        "nethost": nethost_name,
        "world_data": str(args.world_data),
        "config": "AppData/SLForge/slforge.toml (default app-local config)",
    }
    (out / "install-provenance.json").write_text(
        json.dumps(provenance, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    print(json.dumps(provenance, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
