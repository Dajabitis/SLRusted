#!/usr/bin/env python3
"""Package the SLForge SDK and SLForge Developer Tools kits.

Implements the two developer kits from docs/UNIFIED-BUILD.md section 6:

  * SLForge-SDK-<version>.zip           (C# SDK, analyzers, Rust SDK sources, docs)
  * SLForge-DeveloperTools-<version>.zip (CLI, templates, ManifestTool,
                                          inspector, inventory, validators, docs)

Inputs are canonical build outputs. The C# SDK artefacts are supplied with
--sdk-dir (Agent 4's build); the DevTools manifests/inventory use the provided
build output directories. Nothing here rebuilds the server or the SDK; lab/,
benchmarks/, experiments/, data/ and test fixtures are never included.

Usage:
    python -I tools/release/package_toolkits.py --kit all \
        --sdk-dir artifacts/build/win-x64/sdk \
        --manifest-tool-dir slforge/SLForge.ManifestTool/bin/Release/net8.0 \
        --inventory-dir tools/slforge-inventory/bin/Release/net8.0

Run from a clean checkout. Archives are deterministic for a given commit and
SOURCE_DATE_EPOCH and are never overwritten.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import zipfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SDK_API_VERSION = 2
SDK_ASSEMBLY_VERSION = "2.0.0"
FORBIDDEN_TEXT = re.compile(r"-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----")
DEVTOOLS_DENY_SEGMENTS = {"lab", "benchmarks", "experiments", "fixtures", "tests", "__pycache__"}


def fail(message: str) -> None:
    raise SystemExit(message)


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def source_epoch() -> int:
    raw = os.environ.get("SOURCE_DATE_EPOCH") or git("show", "-s", "--format=%ct", "HEAD")
    try:
        epoch = int(raw)
        date = datetime.fromtimestamp(epoch, timezone.utc)
    except (ValueError, OverflowError, OSError) as exc:
        raise SystemExit(f"invalid SOURCE_DATE_EPOCH or Git commit timestamp: {raw!r}") from exc
    if not 1980 <= date.year <= 2107:
        fail("source timestamp is outside the ZIP date range (1980-2107)")
    return epoch


def product_version() -> str:
    version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"', cargo, re.M | re.S)
    if match is None or match.group(1) != version:
        fail(f"VERSION ({version}) does not match [workspace.package].version in Cargo.toml")
    return version


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def copy_regular(source: Path, destination: Path) -> None:
    if source.is_symlink() or not source.is_file():
        fail(f"refusing to stage a non-regular file: {source}")
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(source.read_bytes())


def copy_tree_regular(source: Path, destination: Path) -> int:
    if not source.is_dir():
        fail(f"missing build output directory: {source}")
    count = 0
    for item in sorted(source.rglob("*")):
        if item.is_dir():
            continue
        if item.is_symlink():
            fail(f"refusing to package a symbolic link: {item}")
        if item.suffix.casefold() == ".pdb":
            continue
        relative = item.relative_to(source)
        copy_regular(item, destination / relative)
        count += 1
    return count


def tracked_files(relative_dir: str) -> list[Path]:
    output = subprocess.check_output(
        ["git", "ls-files", "-z", "--", relative_dir], cwd=ROOT
    )
    items = [ROOT / entry for entry in output.decode("utf-8").split("\0") if entry]
    return [item for item in items if item.is_file()]


def copy_tracked(relative_dir: str, destination: Path, *, skip_segments: set[str] | None = None) -> int:
    skip = skip_segments or set()
    count = 0
    prefix = ROOT / relative_dir
    for source in tracked_files(relative_dir):
        relative = source.relative_to(prefix)
        if any(part in skip for part in relative.parts):
            continue
        copy_regular(source, destination / relative)
        count += 1
    return count


def write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def check_stage(stage: Path) -> None:
    for item in stage.rglob("*"):
        if item.is_symlink():
            fail(f"refusing to package a symbolic link: {item}")
        relative = item.relative_to(stage)
        lowered = {part.casefold() for part in relative.parts}
        if lowered & {"data", "appdata", ".git", "benchmarks", "experiments", "__pycache__"}:
            fail(f"refusing to package forbidden path: {relative}")
        if any(part.casefold() == "lab" for part in relative.parts) and relative.parts[:1] == ("slforge",):
            fail(f"refusing to package SLForge lab infrastructure: {relative}")
        if item.name.casefold() in {"central_token_key.json", "schema.json", "slrusted.toml"}:
            fail(f"refusing to package private/local file: {relative}")
        if item.is_file() and item.suffix.casefold() in {".txt", ".md", ".json", ".cs", ".toml", ".py", ".targets"}:
            if FORBIDDEN_TEXT.search(item.read_text(encoding="utf-8", errors="ignore")):
                fail(f"refusing to package a private key in: {relative}")


def manifest_files(stage: Path, manifest_name: str) -> list[dict[str, object]]:
    items = []
    for path in sorted(stage.rglob("*")):
        if not path.is_file():
            continue
        relative = path.relative_to(stage).as_posix()
        if relative in (manifest_name, "SHA256SUMS.txt"):
            continue
        items.append({"path": relative, "size": path.stat().st_size, "sha256": sha256_file(path)})
    return items


def finalize_manifest(stage: Path, kind: str, manifest_name: str, version: str, head: str,
                      dirty: bool, epoch: int) -> dict[str, object]:
    manifest: dict[str, object] = {
        "manifestVersion": 1,
        "kit": kind,
        "productVersion": version,
        "sdkApiVersion": SDK_API_VERSION,
        "sdkAssemblyVersion": SDK_ASSEMBLY_VERSION,
        "gitCommit": head,
        "gitDirty": dirty,
        "sourceDateUtc": datetime.fromtimestamp(epoch, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "files": manifest_files(stage, manifest_name),
    }
    write_text(stage / manifest_name, json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    lines = [
        f"{sha256_file(path)}  {path.relative_to(stage).as_posix()}"
        for path in sorted(stage.rglob("*"))
        if path.is_file() and path.name != "SHA256SUMS.txt"
    ]
    write_text(stage / "SHA256SUMS.txt", "\n".join(lines) + "\n")
    return manifest


def write_archive(stage: Path, archive: Path, epoch: int) -> None:
    if archive.exists() or archive.is_symlink():
        fail(f"refusing to overwrite an existing artifact: {archive}")
    date = datetime.fromtimestamp(epoch, timezone.utc)
    timestamp = (date.year, date.month, date.day, date.hour, date.minute, date.second)
    entries = [path for path in sorted(stage.rglob("*")) if path.is_file()]
    with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as bundle:
        for path in entries:
            relative = path.relative_to(stage)
            info = zipfile.ZipInfo(f"{stage.name}/{relative.as_posix()}", timestamp)
            info.create_system = 3
            executable = relative.name in {"slforge", "slforge.py", "inspector.py"}
            info.external_attr = (0o100000 | (0o755 if executable else 0o644)) << 16
            bundle.writestr(info, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)


def sdk_readme(version: str, head: str) -> str:
    return f"""# SLForge SDK {version}

Product version: {version}
SDK/API generation: {SDK_API_VERSION}
`SLForge.SDK` assembly version: {SDK_ASSEMBLY_VERSION}
Source commit: {head}

## Contents

- `csharp/` — canonical SLForge SDK assembly and XML docs, generated
  `SLForge.Counter`, and analyzer assemblies (from Agent 4's `artifacts/build/<rid>/sdk`).
- `rust-sdk/` — source of the Rust plugin SDK crates (`sl-plugin-api`,
  `slforge-modules`, and the `sl-game::slforge_sdk` surface). These crates are
  workspace members; build them inside an SLRusted workspace checkout.
- `docs/` — SDK developer documentation.
- `sdk-manifest.json` and `SHA256SUMS.txt` — file inventory and checksums.

## Build a C# plugin against this exported SDK

Reference the extracted SDK assembly instead of a project reference, for example:

```xml
<ItemGroup>
  <Reference Include="SLForge.SDK">
    <HintPath>path/to/csharp/SLForge.SDK.dll</HintPath>
    <Private>false</Private>
  </Reference>
  <Analyzer Include="path/to/csharp/analyzers/SLForge.Analyzers.dll" />
</ItemGroup>
```

Compile against the supplied XML documentation, keep the SDK assembly out of
the plugin's `sharedAssemblies`, and set `apiVersion: 2` in `plugin.json`.
Only the files listed in `sdk-manifest.json` are part of the kit; do not copy
private server data or lab/bench infrastructure into a plugin.
"""


def devtools_readme(version: str, head: str) -> str:
    return f"""# SLForge Developer Tools {version}

Product version: {version}
SDK/API generation: {SDK_API_VERSION}
Source commit: {head}

## Contents

- `tools/slforge-cli/` — the `slforge` developer CLI (Python 3, standard library).
- `templates/plugins/` — plugin templates used by `slforge new`.
- `manifest-tool/` — built SLForge ManifestTool and MSBuild targets.
- `tools/slforge-inspector/` — runtime log inspector.
- `tools/slforge-inventory/` — built inventory tool.
- `tools/slforge-nextgen/` — contract validators and generator sources.
- `devtools-manifest.json` and `SHA256SUMS.txt` — inventory and checksums.

Run the CLI from the extracted kit root:

```text
python tools/slforge-cli/slforge.py doctor
python tools/slforge-cli/slforge.py new example.hello --template hello-world --sdk <path-to SDK project>
python tools/slforge-cli/slforge.py build --project ./example.hello
python tools/slforge-cli/slforge.py validate ./example.hello
```

ManifestTool usage is documented in `manifest-tool/README.md`; the inventory
tool runs as `dotnet tools/slforge-inventory/SLForge.Inventory.dll --help`.
The contract validators operate on a repository checkout with the NextGen
contract sources and generated outputs.

The kit never includes `data/`, `slforge/lab/`, benchmarks, experiments, or
test fixtures.
"""


def stage_sdk(stage: Path, sdk_dir: Path, version: str, head: str, epoch: int, dirty: bool) -> dict[str, object]:
    if not sdk_dir.is_dir():
        fail(f"--sdk-dir is not a directory: {sdk_dir}")
    required = ["SLForge.SDK.dll", "SLForge.SDK.xml", "SLForge.Counter.dll"]
    missing = [name for name in required if not (sdk_dir / name).is_file()]
    analyzers = sorted((sdk_dir / "analyzers").glob("*.dll")) if (sdk_dir / "analyzers").is_dir() else []
    if not analyzers:
        missing.append("analyzers/*.dll")
    if missing:
        fail("SDK build output is incomplete; missing: " + ", ".join(missing))
    copied = copy_tree_regular(sdk_dir, stage / "csharp")
    rust = 0
    for relative in ("crates/sl-plugin-api", "crates/slforge-modules", "crates/sl-game/src/slforge_sdk"):
        rust += copy_tracked(relative, stage / "rust-sdk" / relative.removeprefix("crates/"))
    docs = 0
    for item in sorted((ROOT / "docs").glob("SLFORGE-SDK-*.md")):
        copy_regular(item, stage / "docs" / item.name)
        docs += 1
    write_text(stage / "README.md", sdk_readme(version, head))
    check_stage(stage)
    manifest = finalize_manifest(stage, "sdk", "sdk-manifest.json", version, head, dirty, epoch)
    print(f"sdk: staged {copied} csharp files, {rust} rust source files, {docs} docs")
    return manifest


def stage_devtools(stage: Path, manifest_tool_dir: Path, inventory_dir: Path,
                   version: str, head: str, epoch: int, dirty: bool) -> dict[str, object]:
    if not manifest_tool_dir.is_dir():
        fail(f"--manifest-tool-dir is not a directory: {manifest_tool_dir}")
    if not inventory_dir.is_dir():
        fail(f"--inventory-dir is not a directory: {inventory_dir}")
    required_manifest = ["SLForge.ManifestTool.dll", "SLForge.PluginManifest.targets", "SLForge.EmbeddedManifest.targets"]
    missing = [name for name in required_manifest if not (manifest_tool_dir / name).is_file()]
    if not any((inventory_dir / name).is_file() for name in ("SLForge.Inventory.dll", "SLForge.Inventory.exe")):
        missing.append("SLForge.Inventory.dll")
    if missing:
        fail("DevTools build output is incomplete; missing: " + ", ".join(missing))

    copy_tree_regular(manifest_tool_dir, stage / "manifest-tool")
    copy_regular(ROOT / "slforge" / "SLForge.ManifestTool" / "README.md", stage / "manifest-tool" / "README.md")
    if (ROOT / "slforge" / "SLForge.ManifestTool" / "templates").is_dir():
        copy_tree_regular(ROOT / "slforge" / "SLForge.ManifestTool" / "templates", stage / "manifest-tool" / "templates")
    copy_tree_regular(inventory_dir, stage / "tools" / "slforge-inventory")

    cli = copy_tracked("tools/slforge-cli", stage / "tools" / "slforge-cli", skip_segments={"tests"})
    templates = copy_tracked("templates/plugins", stage / "templates" / "plugins")
    inspector = copy_tracked(
        "tools/slforge-inspector",
        stage / "tools" / "slforge-inspector",
        skip_segments={"tests", "fixtures", "__pycache__"},
    )
    validators = 0
    for source in tracked_files("tools/slforge-nextgen"):
        relative = source.relative_to(ROOT / "tools" / "slforge-nextgen")
        if relative.parts[0] in {"differential", "tests"}:
            continue
        if source.suffix.casefold() not in {".py", ".ps1", ".md", ".txt"}:
            continue
        copy_regular(source, stage / "tools" / "slforge-nextgen" / relative)
        validators += 1
    write_text(stage / "README.md", devtools_readme(version, head))
    check_stage(stage)
    manifest = finalize_manifest(stage, "devtools", "devtools-manifest.json", version, head, dirty, epoch)
    print(
        f"devtools: staged {cli} cli files, {templates} template files, "
        f"{inspector} inspector files, {validators} validator files"
    )
    return manifest


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Package SLForge SDK / Developer Tools kits.")
    parser.add_argument("--kit", choices=("sdk", "devtools", "all"), default="all")
    parser.add_argument("--sdk-dir", type=Path, help="Agent 4's SDK build output (csharp/analyzers).")
    parser.add_argument("--manifest-tool-dir", type=Path, help="SLForge.ManifestTool build output directory.")
    parser.add_argument("--inventory-dir", type=Path, help="SLForge.Inventory build output directory.")
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--allow-dirty", action="store_true", help="Development only; manifest records gitDirty=true.")
    args = parser.parse_args(argv)

    if args.kit in ("sdk", "all") and args.sdk_dir is None:
        parser.error("--sdk-dir is required for the sdk kit")
    if args.kit in ("devtools", "all"):
        if args.manifest_tool_dir is None:
            args.manifest_tool_dir = ROOT / "slforge" / "SLForge.ManifestTool" / "bin" / "Release" / "net8.0"
        if args.inventory_dir is None:
            args.inventory_dir = ROOT / "tools" / "slforge-inventory" / "bin" / "Release" / "net8.0"
    args.out = args.out.resolve()
    if any(part.casefold() == "data" for part in args.out.parts):
        fail("refusing to write a kit inside a data directory")

    version = product_version()
    head = git("rev-parse", "HEAD")
    dirty = bool(git("status", "--porcelain"))
    if dirty and not args.allow_dirty:
        fail("refusing to package an uncommitted or untracked working tree (use --allow-dirty only for development)")
    epoch = source_epoch()
    args.out.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory() as tmp:
        if args.kit in ("sdk", "all"):
            name = f"SLForge-SDK-{version}"
            stage = Path(tmp) / name
            stage.mkdir()
            manifest = stage_sdk(stage, args.sdk_dir.resolve(), version, head, epoch, dirty)
            archive = args.out / f"{name}.zip"
            write_archive(stage, archive, epoch)
            write_text(args.out / f"{name}.manifest.json", json.dumps(manifest, indent=2, sort_keys=True) + "\n")
            write_text(args.out / f"{name}.zip.sha256", f"{sha256_file(archive)}  {archive.name}\n")
            print(f"packaged {archive}")
        if args.kit in ("devtools", "all"):
            name = f"SLForge-DeveloperTools-{version}"
            stage = Path(tmp) / name
            stage.mkdir()
            manifest = stage_devtools(
                stage,
                args.manifest_tool_dir.resolve(),
                args.inventory_dir.resolve(),
                version,
                head,
                epoch,
                dirty,
            )
            archive = args.out / f"{name}.zip"
            write_archive(stage, archive, epoch)
            write_text(args.out / f"{name}.manifest.json", json.dumps(manifest, indent=2, sort_keys=True) + "\n")
            write_text(args.out / f"{name}.zip.sha256", f"{sha256_file(archive)}  {archive.name}\n")
            print(f"packaged {archive}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
