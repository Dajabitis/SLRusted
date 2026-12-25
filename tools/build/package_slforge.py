#!/usr/bin/env python3
"""Package the SLForge SDK and Developer Tools kits for one target RID.

Pipeline entry point (docs/UNIFIED-BUILD.md section 6):

    python -I tools/build/package_slforge.py \
        --rid win-x64|linux-x64 \
        --slforge-build artifacts/build/<rid>/slforge \
        --out dist [--e2e]

Outputs:
    SLForge-SDK-v<version>.zip
    SLForge-SDK-v<version>.json
    SLForge-DeveloperTools-v<version>.zip
    SLForge-DeveloperTools-v<version>.json

The SDK kit is a developer kit: the exported C# SDK/analyzers, Rust SDK
sources, and documentation. It never contains the server runtime, data/,
demo/lab content, benchmarks, experiments, private keys or test fixtures.

The DevTools kit ships the CLI, templates, ManifestTool, inspector, inventory
and contract validators. ManifestTool and inventory are built from canonical
sources with the local .NET SDK unless prebuilt directories are supplied with
--manifest-tool-dir / --inventory-dir.

Archives use ordinal POSIX path ordering, commit timestamp, fixed permissions,
and exact Git blob bytes for clean tracked source payloads (not checkout-specific
line endings). Managed build outputs retain their original bytes and provenance.
Archives are never silently overwritten. A repeated
packaging of the same bytes for another RID only adds that RID to the sidecar's
"targets" list.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
from managed_sdk import ManagedSdkError, probe_version
from portable_managed import (PortableBuildError, canonical_snapshot, canonical_text,
                              portable_arguments, portable_environment, portable_receipt)
SDK_API_VERSION = 2
SDK_CONTRACT_VERSION = "2.0.0"
RUST_SDK_CRATES = ("sl-plugin-api", "slforge-modules", "sl-game/src/slforge_sdk")
TARGETS = ("win-x64", "linux-x64")
REQUIRED_SDK_FILES = {
    "SLForge.SDK.dll", "SLForge.SDK.xml", "SLForge.Counter.dll",
    "analyzers/SLForge.Analyzers.dll",
}
PRIVATE_KEY = re.compile(r"-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----")


def fail(message: str) -> None:
    raise SystemExit(f"FAIL: {message}")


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


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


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


def copy_tree_regular(source: Path, destination: Path, *, suffix_exclude: set[str] | None = None) -> int:
    if not source.is_dir():
        fail(f"missing directory: {source}")
    excluded = suffix_exclude or set()
    count = 0
    for item in sorted(source.rglob("*")):
        if item.is_dir():
            continue
        if item.is_symlink():
            fail(f"refusing to package a symbolic link: {item}")
        if item.suffix.casefold() in excluded:
            continue
        copy_regular(item, destination / item.relative_to(source))
        count += 1
    return count


def tracked_files(relative_dir: str) -> list[Path]:
    output = subprocess.check_output(["git", "ls-files", "-z", "--", relative_dir], cwd=ROOT)
    return [ROOT / entry for entry in output.decode("utf-8").split("\0") if entry]


def copy_repository_source(source: Path, destination: Path, *, clean_commit: str | None) -> None:
    if clean_commit is None:
        copy_regular(source, destination)
        return
    if source.is_symlink() or not source.is_file():
        fail(f"refusing to stage a non-regular file: {source}")
    relative = source.relative_to(ROOT).as_posix()
    # Use the exact committed bytes, not a platform-specific smudged checkout.
    data = subprocess.check_output(["git", "cat-file", "blob", f"{clean_commit}:{relative}"], cwd=ROOT)
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(data)


def sdk_document_files() -> list[Path]:
    docs = ROOT / "docs"
    files = sorted(
        (path for path in tracked_files("docs")
         if path.parent == docs and path.name.casefold().startswith("slforge-sdk-")
         and path.suffix.casefold() == ".md"),
        key=lambda path: path.name,
    )
    if len({path.name.casefold() for path in files}) != len(files):
        fail("SDK documentation contains case-insensitive filename collisions")
    return files


def copy_tracked(relative_dir: str, destination: Path, *, clean_commit: str | None,
                 skip_segments: set[str] | None = None) -> int:
    skip = skip_segments or set()
    count = 0
    prefix = ROOT / relative_dir
    for source in tracked_files(relative_dir):
        relative = source.relative_to(prefix)
        if any(part in skip for part in relative.parts):
            continue
        copy_repository_source(source, destination / relative, clean_commit=clean_commit)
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
        parts = [part.casefold() for part in relative.parts]
        if set(parts) & {"data", "appdata", ".git", "benchmarks", "experiments", "fixtures", "tests", "__pycache__"}:
            fail(f"refusing to package forbidden path: {relative}")
        if any(part in {"lab", "bench"} for part in parts):
            fail(f"refusing to package lab/bench infrastructure: {relative}")
        if item.name.casefold() in {"central_token_key.json", "slrusted.toml"}:
            fail(f"refusing to package private/local file: {relative}")
        if item.is_file() and item.suffix.casefold() in {
            ".txt", ".md", ".json", ".cs", ".toml", ".py", ".targets", ".xml"
        }:
            if PRIVATE_KEY.search(item.read_text(encoding="utf-8", errors="ignore")):
                fail(f"refusing to package a private key in: {relative}")


def stage_manifest_files(stage: Path, manifest_name: str) -> list[dict[str, object]]:
    items = []
    for path in sorted(stage.rglob("*"), key=lambda path: path.relative_to(stage).as_posix()):
        if not path.is_file():
            continue
        relative = path.relative_to(stage).as_posix()
        if relative in (manifest_name, "SHA256SUMS.txt"):
            continue
        items.append({"path": relative, "size": path.stat().st_size, "sha256": sha256_file(path)})
    return items


def finalize_manifest(stage: Path, kind: str, manifest_name: str, version: str, head: str,
                      dirty: bool, epoch: int) -> dict[str, object]:
    contents = sorted({path.relative_to(stage).parts[0] for path in stage.rglob("*") if path.is_file()})
    manifest: dict[str, object] = {
        "manifestVersion": 1,
        "kit": kind,
        "version": version,
        "productVersion": version,
        "sdkApiVersion": SDK_API_VERSION,
        "sdkContractVersion": SDK_CONTRACT_VERSION,
        "sdkAssemblyVersion": SDK_CONTRACT_VERSION,
        "gitCommit": head,
        "gitDirty": dirty,
        "sourceDateUtc": datetime.fromtimestamp(epoch, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "topLevelEntries": contents,
        "files": stage_manifest_files(stage, manifest_name),
    }
    if kind == "sdk":
        manifest["rustSdk"] = {"included": True, "crates": list(RUST_SDK_CRATES)}
    write_text(stage / manifest_name, json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    lines = [
        f"{sha256_file(path)}  {path.relative_to(stage).as_posix()}"
        for path in sorted(stage.rglob("*"), key=lambda path: path.relative_to(stage).as_posix())
        if path.is_file() and path.name != "SHA256SUMS.txt"
    ]
    write_text(stage / "SHA256SUMS.txt", "\n".join(lines) + "\n")
    return manifest


def write_archive(stage: Path, archive: Path, epoch: int) -> None:
    if archive.exists() or archive.is_symlink():
        fail(f"refusing to overwrite an existing artifact: {archive}")
    date = datetime.fromtimestamp(epoch, timezone.utc)
    timestamp = (date.year, date.month, date.day, date.hour, date.minute, date.second)
    entries = sorted((path for path in stage.rglob("*") if path.is_file()),
                     key=lambda path: path.relative_to(stage).as_posix())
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
`SLForge.SDK` contract assembly version: {SDK_CONTRACT_VERSION}
Source commit: {head}

## Contents

- `csharp/` — exported SLForge SDK assembly and XML docs, generated
  `SLForge.Counter`, and analyzer assemblies.
- `rust-sdk/` — source of the Rust plugin SDK crates (`sl-plugin-api`,
  `slforge-modules`, and the `sl-game::slforge_sdk` surface). These are
  workspace members; build them inside an SLRusted workspace checkout.
- `docs/` — SDK developer documentation.
- `sdk-manifest.json` and `SHA256SUMS.txt` — inventory and checksums.

This is a developer kit, not the server: it contains no host runtime, server
configuration or data.

## Build a C# plugin against this exported SDK

Reference the extracted SDK assembly directly (do not copy it into the plugin
output):

```xml
<ItemGroup>
  <Reference Include="SLForge.SDK">
    <HintPath>path/to/csharp/SLForge.SDK.dll</HintPath>
    <Private>false</Private>
  </Reference>
  <Analyzer Include="path/to/csharp/analyzers/SLForge.Analyzers.dll" />
</ItemGroup>
```

The DevTools `slforge new --sdk <path>/SLForge.SDK.dll` accepts this exported
assembly and emits the reference above automatically. Set `apiVersion: 2` in
`plugin.json` and keep the SDK assembly out of `sharedAssemblies`.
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
python tools/slforge-cli/slforge.py new example.hello --template hello-world --sdk <path>/SLForge.SDK.dll
python tools/slforge-cli/slforge.py validate ./example.hello/plugin.json --manifest-only
python tools/slforge-cli/slforge.py build --project ./example.hello --configuration Release
```

The SDK project warning from `doctor` is expected in an extracted kit: pass the
matching exported SDK assembly to `new` as shown above. A .NET SDK that builds
`net8.0` projects must be on PATH for `build`.

Create a fresh `./example.hello-package` directory. Copy these two files into it
as direct siblings, not the contents of the entire project or `bin/`:

- `./example.hello/plugin.json`
- `./example.hello/bin/Release/net8.0/ExampleHelloPlugin.dll`

Do not copy `SLForge.SDK.dll` or list it as a shared assembly. Validate and pack
that flat directory, then validate the resulting distribution archive:

```text
python tools/slforge-cli/slforge.py validate ./example.hello-package
python tools/slforge-cli/slforge.py pack ./example.hello-package --out ./example.hello.sfpkg
python tools/slforge-cli/slforge.py validate ./example.hello.sfpkg
```

The host loads the installed flat plugin directory, not the `.sfpkg` archive
itself. Extract a validated archive to the configured plugins directory before
loading it through the server command `slforge load example.hello`.

ManifestTool usage is documented in `manifest-tool/README.md`; the inventory
tool runs as `dotnet tools/slforge-inventory/SLForge.Inventory.dll --help`.
The contract validators operate on a repository checkout with the NextGen
contract sources and generated outputs.

The kit never includes `data/`, `slforge/lab/`, benchmarks, experiments, or
test fixtures.
"""


def verify_sdk_files(directory: Path, expected: dict[str, dict]) -> None:
    if directory.is_symlink() or not directory.is_dir():
        fail(f"missing SDK export directory: {directory}")
    actual = {}
    for path in directory.rglob("*"):
        if path.is_symlink():
            fail(f"refusing SDK symlink: {path}")
        if path.is_dir():
            continue
        if not path.is_file():
            fail(f"refusing non-regular SDK file: {path}")
        actual[path.relative_to(directory).as_posix()] = path
    missing = expected.keys() - actual.keys()
    extra = actual.keys() - expected.keys()
    if missing or extra:
        fail(f"SDK export manifest inventory differs: missing={sorted(missing)}, extra={sorted(extra)}")
    for relative, entry in expected.items():
        path = actual[relative]
        if (type(entry.get("size")) is not int or entry["size"] != path.stat().st_size
                or entry.get("sha256") != sha256_file(path)):
            fail(f"SDK export digest or size differs: {relative}")


def load_sdk_source(slforge_build: Path, version: str, head: str, rid: str
                    ) -> tuple[Path, dict, dict[str, dict]]:
    """Require the canonical source staging manifest and its exact SDK inventory."""
    source_manifest = slforge_build / "manifest.json"
    if source_manifest.is_symlink() or not source_manifest.is_file():
        fail(f"missing source SLForge build manifest: {source_manifest}")
    raw = source_manifest.read_bytes()
    try:
        metadata = json.loads(raw)
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        fail(f"invalid source SLForge build manifest: {error}")
    if not isinstance(metadata, dict) or metadata.get("schema") != "slforge-runtime-manifest-1":
        fail("unsupported source SLForge build manifest schema")
    for field, value in (("git_commit", head), ("product_version", version), ("target", rid)):
        if metadata.get(field) != value:
            fail(f"source SLForge build manifest {field} differs from requested build")
    if not isinstance(metadata.get("files"), list):
        fail("source SLForge build manifest has no file inventory")
    sdk_files = {}
    folded = set()
    for entry in metadata["files"]:
        if not isinstance(entry, dict) or not isinstance(entry.get("path"), str):
            fail("source SLForge build manifest contains an invalid file entry")
        path = entry["path"]
        if not path.casefold().startswith("sdk/"):
            continue
        if not path.startswith("sdk/"):
            fail(f"noncanonical SDK export path: {path}")
        relative = path.removeprefix("sdk/")
        if relative.casefold() in folded:
            fail(f"duplicate SDK export path: {path}")
        folded.add(relative.casefold())
        sdk_files[relative] = entry
    missing = REQUIRED_SDK_FILES - sdk_files.keys()
    if missing:
        fail(f"source manifest is missing required SDK files: {sorted(missing)}")
    sdk_dir = slforge_build / "sdk"
    verify_sdk_files(sdk_dir, sdk_files)
    source_build = {
        "manifest_sha256": sha256_bytes(raw), "git_commit": head,
        "product_version": version, "target": rid,
    }
    return sdk_dir, source_build, sdk_files


def stage_sdk(stage: Path, sdk_dir: Path, version: str, head: str, dirty: bool,
              sdk_files: dict[str, dict]) -> None:
    # Re-check the source after building tools, then verify the copied bytes too.
    verify_sdk_files(sdk_dir, sdk_files)
    copied = copy_tree_regular(sdk_dir, stage / "csharp", suffix_exclude={".pdb"})
    exported = {path: entry for path, entry in sdk_files.items()
                if Path(path).suffix.casefold() != ".pdb"}
    verify_sdk_files(stage / "csharp", exported)
    clean_commit = None if dirty else head
    rust = 0
    for relative in RUST_SDK_CRATES:
        rust += copy_tracked("crates/" + relative, stage / "rust-sdk" / relative,
                             clean_commit=clean_commit)
    docs = 0
    for item in sdk_document_files():
        copy_repository_source(item, stage / "docs" / item.name, clean_commit=clean_commit)
        docs += 1
    write_text(stage / "README.md", sdk_readme(version, head))
    check_stage(stage)
    finalize_manifest(stage, "sdk", "sdk-manifest.json", version, head, dirty, source_epoch())
    print(f"sdk: staged {copied} csharp files, {rust} rust source files, {docs} docs")


def build_dotnet_tool(csproj: Path, out_dir: Path, dotnet: str,
                      clean_commit: str | None = None) -> dict | None:
    environment = dict(os.environ, DOTNET_CLI_TELEMETRY_OPTOUT="1", DOTNET_NOLOGO="1")
    # ManifestTool references MSBuild assemblies from the selected SDK.
    workdir = ROOT / "slforge"
    try:
        version = probe_version(dotnet, workdir, environment)
    except ManagedSdkError as error:
        fail(str(error))
    print(f"Managed tool SDK: {version}")

    def publish(project: Path, args: list[str], env: dict[str, str]) -> None:
        command = [dotnet, "publish", str(project), "-c", "Release", "--nologo",
                   "-p:UseAppHost=false", *args, "-o", str(out_dir)]
        completed = subprocess.run(command, cwd=workdir, env=env,
                                   text=True, capture_output=True)
        sys.stdout.write(completed.stdout)
        sys.stderr.write(completed.stderr)
        if completed.returncode != 0:
            fail(f"dotnet publish failed for {project} with exit code {completed.returncode}")

    if clean_commit is None:
        publish(csproj, [], environment)
        return None
    try:
        project = csproj.relative_to(ROOT).as_posix()
        with tempfile.TemporaryDirectory(prefix="portable-devtool-", dir=out_dir.parent) as temporary:
            work = Path(temporary)
            snapshot = canonical_snapshot(ROOT, work / "source", clean_commit)
            receipt_dir = work / "receipts"
            args = portable_arguments(snapshot, project, clean_commit, receipt_dir)
            publish(snapshot / project, args, portable_environment(environment))
            receipt = portable_receipt(ROOT, snapshot, clean_commit, receipt_dir, project)
            receipt["text_outputs"] = []
            for suffix in (".deps.json", ".runtimeconfig.json"):
                output = out_dir / (csproj.stem + suffix)
                if output.is_file():
                    # No inventory has been written yet. Preserve raw/canonical hashes;
                    # compiled DLL/PDB and external receipts are never normalized.
                    receipt["text_outputs"].append(canonical_text(output, output))
            return receipt
    except PortableBuildError as error:
        fail(str(error))


def stage_devtools(stage: Path, manifest_tool_dir: Path, inventory_dir: Path,
                   version: str, head: str, dirty: bool) -> None:
    required = ["SLForge.ManifestTool.dll", "SLForge.PluginManifest.targets", "SLForge.EmbeddedManifest.targets"]
    missing = [name for name in required if not (manifest_tool_dir / name).is_file()]
    if not any((inventory_dir / name).is_file() for name in ("SLForge.Inventory.dll", "SLForge.Inventory.exe")):
        missing.append("SLForge.Inventory.dll")
    if missing:
        fail("DevTools build output is incomplete; missing: " + ", ".join(missing))

    clean_commit = None if dirty else head
    copy_tree_regular(manifest_tool_dir, stage / "manifest-tool", suffix_exclude={".pdb"})
    copy_repository_source(ROOT / "slforge" / "SLForge.ManifestTool" / "README.md",
                           stage / "manifest-tool" / "README.md", clean_commit=clean_commit)
    if (ROOT / "slforge" / "SLForge.ManifestTool" / "templates").is_dir():
        copy_tracked("slforge/SLForge.ManifestTool/templates", stage / "manifest-tool" / "templates",
                     clean_commit=clean_commit)
    copy_tree_regular(inventory_dir, stage / "tools" / "slforge-inventory", suffix_exclude={".pdb"})

    cli = copy_tracked("tools/slforge-cli", stage / "tools" / "slforge-cli",
                       clean_commit=clean_commit, skip_segments={"tests"})
    templates = copy_tracked("templates/plugins", stage / "templates" / "plugins", clean_commit=clean_commit)
    inspector = copy_tracked(
        "tools/slforge-inspector",
        stage / "tools" / "slforge-inspector",
        clean_commit=clean_commit, skip_segments={"tests", "fixtures", "__pycache__"},
    )
    validators = 0
    for source in tracked_files("tools/slforge-nextgen"):
        relative = source.relative_to(ROOT / "tools" / "slforge-nextgen")
        if relative.parts[0] in {"differential", "tests"}:
            continue
        if source.suffix.casefold() not in {".py", ".ps1", ".md", ".txt"}:
            continue
        copy_repository_source(source, stage / "tools" / "slforge-nextgen" / relative,
                               clean_commit=clean_commit)
        validators += 1
    write_text(stage / "README.md", devtools_readme(version, head))
    check_stage(stage)
    finalize_manifest(stage, "devtools", "devtools-manifest.json", version, head, dirty, source_epoch())
    print(
        f"devtools: staged {cli} cli files, {templates} template files, "
        f"{inspector} inspector files, {validators} validator files"
    )


def write_sidecar(sidecar: Path, data: dict[str, object]) -> None:
    if sidecar.exists():
        existing = json.loads(sidecar.read_text(encoding="utf-8"))
        if existing.get("sha256") != data["sha256"]:
            fail(f"existing sidecar {sidecar} describes different bytes; refusing to overwrite")
        targets = sorted(set(existing.get("targets", [existing.get("target")]) + [data["target"]]))
        data["targets"] = targets
        if isinstance(existing.get("source_build"), dict) and isinstance(data.get("source_build"), dict):
            data["source_build"] = {**existing["source_build"], **data["source_build"]}
    else:
        data["targets"] = [data["target"]]
    # The singular target is a compatibility representative, not the last writer.
    # A two-RID sidecar must not depend on which identical archive arrived first.
    data["target"] = data["targets"][0]
    write_text(sidecar, json.dumps(data, indent=2, sort_keys=True) + "\n")


def package_one(kit: str, name: str, out: Path, target: str, version: str, head: str,
                dirty: bool, populate, source_build: dict | None = None) -> dict[str, object]:
    archive = out / f"{name}.zip"
    sidecar = out / f"{name}.json"
    epoch = source_epoch()
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        populate(stage, dirty)
        manifest_name = "sdk-manifest.json" if kit == "sdk" else "devtools-manifest.json"
        manifest = json.loads((stage / manifest_name).read_text(encoding="utf-8"))
        temporary_archive = Path(tmp) / f"{name}.zip"
        write_archive(stage, temporary_archive, epoch)
        new_sha = sha256_file(temporary_archive)
        if archive.exists():
            if sha256_file(archive) != new_sha:
                fail(f"refusing to overwrite an existing artifact with different bytes: {archive}")
            print(f"keeping existing identical artifact {archive.name}")
        else:
            shutil.move(str(temporary_archive), archive)
    archive_sha = sha256_file(archive)
    data: dict[str, object] = {
        "name": archive.name,
        "sha256": archive_sha,
        "size": archive.stat().st_size,
        "version": version,
        "product_version": version,
        "git_commit": head,
        "target": target,
        "kit": kit,
        "sdk_contract_version": SDK_CONTRACT_VERSION,
        "sdk_api_version": SDK_API_VERSION,
        "archive_files": len(manifest["files"]) + 2,
        "top_level": manifest.get("topLevelEntries", []),
        "rust_sdk": manifest.get("rustSdk"),
        "source_build": {target: source_build} if source_build is not None else None,
    }
    write_sidecar(sidecar, data)
    print(f"packaged {archive.name} sha256={archive_sha}")
    return data


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Package SLForge SDK / Developer Tools kits for one RID.")
    parser.add_argument("--rid", choices=TARGETS, required=True)
    parser.add_argument("--slforge-build", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--e2e", action="store_true", help="Run the plugin E2E against the built kits.")
    parser.add_argument("--server-install", type=Path, help="Clean server install used by --e2e.")
    parser.add_argument("--manifest-tool-dir", type=Path,
                        help="Prebuilt ManifestTool directory (DevTools provenance HOLD).")
    parser.add_argument("--inventory-dir", type=Path,
                        help="Prebuilt inventory directory (DevTools provenance HOLD).")
    parser.add_argument("--allow-dirty", action="store_true", help="Development only; sidecars record gitDirty=true.")
    args = parser.parse_args(argv)

    args.out = args.out.resolve()
    if any(part.casefold() == "data" for part in args.out.parts):
        fail("refusing to write a kit inside a data directory")
    args.out.mkdir(parents=True, exist_ok=True)
    version = product_version()
    head = git("rev-parse", "HEAD")
    dirty = bool(git("status", "--porcelain"))
    if dirty and not args.allow_dirty:
        fail("refusing to package an uncommitted or untracked working tree")
    slforge_build = args.slforge_build.resolve()
    sdk_dir, source_build, sdk_files = load_sdk_source(slforge_build, version, head, args.rid)
    tool_provenance = {
        "status": "HOLD" if args.manifest_tool_dir or args.inventory_dir else "BUILT_CURRENT_SOURCE",
    }
    if tool_provenance["status"] == "HOLD":
        tool_provenance["reason"] = "prebuilt managed tool directories have no build receipt"
        print("WARNING: DevTools provenance HOLD: " + tool_provenance["reason"])

    with tempfile.TemporaryDirectory() as tmp:
        temp_root = Path(tmp)
        manifest_tool_dir = args.manifest_tool_dir
        inventory_dir = args.inventory_dir
        if manifest_tool_dir is None or inventory_dir is None:
            dotnet = shutil.which("dotnet")
            if dotnet is None:
                fail("dotnet is required to build ManifestTool/inventory (or pass their prebuilt directories)")
            if manifest_tool_dir is None:
                manifest_tool_dir = temp_root / "manifest-tool"
                receipt = build_dotnet_tool(ROOT / "slforge" / "SLForge.ManifestTool" / "SLForge.ManifestTool.csproj",
                                            manifest_tool_dir, dotnet, None if dirty else head)
                if receipt is not None:
                    tool_provenance.setdefault("portable_managed_inputs", []).append(receipt)
            if inventory_dir is None:
                inventory_dir = temp_root / "inventory"
                receipt = build_dotnet_tool(ROOT / "tools" / "slforge-inventory" / "SLForge.Inventory.csproj",
                                            inventory_dir, dotnet, None if dirty else head)
                if receipt is not None:
                    tool_provenance.setdefault("portable_managed_inputs", []).append(receipt)

        sdk_name = f"SLForge-SDK-v{version}"
        sdk_sidecar = package_one(
            "sdk", sdk_name, args.out, args.rid, version, head, dirty,
            lambda stage, current_dirty: stage_sdk(stage, sdk_dir, version, head, current_dirty, sdk_files),
            source_build=source_build,
        )
        tools_name = f"SLForge-DeveloperTools-v{version}"
        tools_sidecar = package_one(
            "devtools", tools_name, args.out, args.rid, version, head, dirty,
            lambda stage, current_dirty: stage_devtools(
                stage, manifest_tool_dir.resolve(), inventory_dir.resolve(), version, head, current_dirty
            ),
            source_build=tool_provenance,
        )

    if args.e2e:
        e2e_script = ROOT / "tools" / "build" / "e2e_plugin.py"
        if not e2e_script.is_file():
            fail(f"--e2e requested but {e2e_script} does not exist")
        server_install = args.server_install
        if server_install is None:
            env_install = os.environ.get("SLFORGE_E2E_SERVER_INSTALL")
            candidates = [
                Path(env_install) if env_install else None,
                slforge_build / "server-install",
                slforge_build.parent / "server-install",
                slforge_build.parent / "server",
            ]
            server_install = next((item for item in candidates if item is not None and item.is_dir()), None)
            if server_install is None:
                fail("--e2e needs a clean server install: pass --server-install DIR or set SLFORGE_E2E_SERVER_INSTALL")
            print(f"e2e: using clean server install {server_install}")
        command = [
            sys.executable, "-I", str(e2e_script),
            "--sdk-archive", str(args.out / f"{sdk_name}.zip"),
            "--devtools-archive", str(args.out / f"{tools_name}.zip"),
            "--rid", args.rid,
            "--out", str(args.out / "e2e"),
            "--server-install", str(server_install.resolve()),
        ]
        completed = subprocess.run(command, cwd=str(ROOT))
        if completed.returncode != 0:
            fail(f"plugin E2E failed with exit code {completed.returncode}")
        for sidecar, data in ((args.out / f"{sdk_name}.json", sdk_sidecar), (args.out / f"{tools_name}.json", tools_sidecar)):
            data["e2e"] = {"status": "PASS", "out": str(args.out / "e2e")}
            write_text(sidecar, json.dumps(data, indent=2, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
