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
import gzip
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from datetime import datetime, timezone
from pathlib import Path

# Python -I excludes the script directory; resolve only this sibling helper.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import private_runtime

ROOT = Path(__file__).resolve().parents[2]
DIST_FILES = ROOT / "tools" / "release" / "assets"
PLATFORMS = {
    "Windows": ("windows", "x86_64-pc-windows-msvc", ".zip"),
    "Linux": ("linux", "x86_64-unknown-linux-gnu", ".tar.gz"),
}
EXECUTABLES = {"slrusted", "slrusted.exe", "start-server.sh"}
RELEASE_DOCS = ("INSTALLATION.md",)
RIDS = {"windows": "win-x64", "linux": "linux-x64"}
NETHOST = {"windows": "nethost.dll", "linux": "libnethost.so"}
# The unified server kit embeds one SLForge runtime payload. These host assemblies
# must all come from that payload; a partial publish is never packaged.
SLFORGE_REQUIRED_HOST_FILES = (
    "SLForge.Host.Game.dll",
    "SLForge.Host.Game.deps.json",
    "SLForge.Host.Game.runtimeconfig.json",
    "SLForge.Host.Loader.dll",
    "SLForge.Host.Packages.dll",
    "SLForge.SDK.dll",
    "SLForge.NextGen.Contracts.dll",
    "SLForge.NextGen.Runtime.dll",
)
# The managed host must agree with the native binary on the product version.
PRODUCT_VERSION_FILE = ROOT / "VERSION"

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


def require_release_fixtures() -> str:
    """Select the release fixture gate explicitly; there is no implicit waiver.

    REV-0600: the strict preflight needs original PB2 data and host binaries,
    which a GitHub-hosted tag runner does not have. The packager therefore
    requires the caller to declare one of two modes:

      strict            run `strict_release_workspace_fixtures` (fails closed on
                        any missing input). Used in the controlled fixture env.
      hosted-data-free  record that the strict preflight was NOT RUN and that
                        this tag is qualified only by the data-free release
                        gate (fmt, clippy, synthetic workspace tests, package
                        self-tests). Must be explicitly declared by the tag
                        workflow and is written into the release manifest.

    Any other value (including unset) is an error. This prevents both an
    accidental release without the strict gate and an accidental hard failure
    of the tag workflow whose inputs cannot exist on a hosted runner.
    """
    mode = os.environ.get("SLRUSTED_RELEASE_FIXTURE_PREFLIGHT", "")
    if mode == "strict":
        env = os.environ.copy()
        env["SLRUSTED_STRICT_FIXTURES"] = "1"
        subprocess.check_call(
            ["cargo", "test", "--locked", "-p", "sl-proto", "--test",
             "release_fixture_preflight", "--jobs", "2", "--",
             "strict_release_workspace_fixtures", "--exact"],
            cwd=ROOT, env=env,
        )
        return "strict-preflight-passed"
    if mode == "hosted-data-free":
        print(
            "release fixture gate: hosted-data-free; strict preflight NOT RUN "
            "(requires original data; Full Parity remains a separate local gate)"
        )
        return "hosted-data-free-strict-preflight-not-run"
    raise SystemExit(
        "SLRUSTED_RELEASE_FIXTURE_PREFLIGHT must be 'strict' or "
        "'hosted-data-free' (got %r); refusing to package without declaring "
        "how fixture verification is handled" % (mode,)
    )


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
            if re.search(r"-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----", text):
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
    runtime_modes = private_runtime.archive_file_modes(stage)
    entries = [p for p in sorted(stage.rglob("*")) if p.is_file()]
    # Write on the same filesystem under a private staging name. A completed archive
    # becomes visible at the final name in one no-overwrite operation. A failed write
    # leaves the final name untouched, and a competing writer cannot be overwritten.
    with tempfile.TemporaryDirectory(prefix=".release-", dir=archive.parent) as temp:
        staged_archive = Path(temp) / archive.name
        with staged_archive.open("xb") as output:
            if archive.name.endswith(".tar.gz"):
                with gzip.GzipFile(fileobj=output, filename="", mode="wb", mtime=epoch) as gz:
                    with tarfile.open(fileobj=gz, mode="w") as tar:
                        for p in entries:
                            info = tarfile.TarInfo(p.relative_to(stage.parent).as_posix())
                            info.mtime = epoch
                            info.mode = runtime_modes.get(p.relative_to(stage).as_posix(),
                                                          0o755 if p.name in EXECUTABLES else 0o644)
                            info.size = p.stat().st_size
                            with p.open("rb") as source:
                                tar.addfile(info, source)
            else:
                timestamp = (date.year, date.month, date.day, date.hour, date.minute, date.second)
                with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
                    for p in entries:
                        info = zipfile.ZipInfo(p.relative_to(stage.parent).as_posix(), timestamp)
                        info.create_system = 3
                        mode = runtime_modes.get(p.relative_to(stage).as_posix(),
                                                 0o755 if p.name in EXECUTABLES else 0o644)
                        info.external_attr = (0o100000 | mode) << 16
                        z.writestr(info, p.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
        try:
            os.link(staged_archive, archive)
        except FileExistsError as exc:
            raise SystemExit(f"refusing to overwrite existing archive: {archive}") from exc
        except OSError as exc:
            raise SystemExit(f"cannot atomically publish archive {archive}: {exc}") from exc


def copy_file(source: Path, destination: Path) -> None:
    if source.is_symlink() or not source.is_file():
        raise SystemExit(f"refusing to stage a non-regular file: {source}")
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, destination)


def copy_tree(source: Path, destination: Path) -> int:
    """Copy a payload directory without symlinks; return the file count."""
    if source.is_symlink() or not source.is_dir():
        raise SystemExit(f"refusing to stage a non-directory payload: {source}")
    count = 0
    for entry in sorted(source.rglob("*")):
        if entry.is_symlink():
            raise SystemExit(f"refusing to stage a symbolic link: {entry}")
        if entry.is_dir():
            continue
        if not entry.is_file():
            raise SystemExit(f"refusing to stage a non-regular file: {entry}")
        target = destination / entry.relative_to(source)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(entry, target)
        count += 1
    return count


def read_component_runtime(host: Path) -> dict:
    """The native nethost/hostfxr component API supports only FDD, not SCD apps."""
    config = host / "SLForge.Host.Game.runtimeconfig.json"
    try:
        options = json.loads(config.read_text(encoding="utf-8-sig"))["runtimeOptions"]
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise SystemExit("invalid SLForge component runtimeconfig") from error
    if not isinstance(options, dict) or "includedFrameworks" in options:
        raise SystemExit("SLForge native host requires a framework-dependent .NET component, not a self-contained app")
    dependency = options.get("framework")
    if (options.get("tfm") != "net8.0" or not isinstance(dependency, dict) or
            dependency.get("name") != "Microsoft.NETCore.App" or
            not isinstance(dependency.get("version"), str) or
            not re.fullmatch(r"8\.0\.\d+", dependency["version"])):
        raise SystemExit("SLForge component must declare the .NET 8 Microsoft.NETCore.App runtime")
    return {"self_contained": False, "framework": "net8.0",
            "deployment": "framework-dependent", "required_runtime": dependency}

def load_slforge_payload(payload: Path, head: str, pkg_version: str,
                         target: str, os_name: str) -> tuple[dict, Path, Path]:
    metadata = json.loads((payload / "manifest.json").read_text(encoding="utf-8-sig"))
    if metadata.get("git_commit") != head:
        raise SystemExit("SLForge payload was built from a different Git revision")
    if metadata.get("product_version") != pkg_version:
        raise SystemExit("SLForge payload product version differs from the server")
    # The payload is staged per .NET RID (win-x64 / linux-x64), while the
    # server package is keyed by its Rust target triple. They name the same
    # platform in different vocabularies; compare against the server's RID.
    if metadata.get("target") != RIDS[os_name]:
        raise SystemExit("SLForge payload target differs from the server")
    if not isinstance(metadata.get("abi"), dict):
        raise SystemExit("SLForge payload does not record the ABI contract")
    host = payload / "host"
    for name in SLFORGE_REQUIRED_HOST_FILES:
        if not (host / name).is_file():
            raise SystemExit(f"SLForge host payload is incomplete: missing {name}")
    if metadata.get("runtime") != read_component_runtime(host):
        raise SystemExit("SLForge build runtime manifest differs from the component runtimeconfig")
    nethost = metadata.get("nethost", {}).get(RIDS[os_name], "")
    if not nethost:
        raise SystemExit("SLForge payload does not name its nethost library")
    nethost_path = (payload / nethost).resolve()
    if payload.resolve() not in nethost_path.parents or not nethost_path.is_file():
        raise SystemExit("SLForge payload nethost library is missing or unsafe")
    host_entry = metadata.get("host_entry", "host/SLForge.Host.Game.dll")
    if host_entry != "host/SLForge.Host.Game.dll":
        raise SystemExit("SLForge host entry must be host/SLForge.Host.Game.dll")
    return metadata, payload / "host", nethost_path


def runtime_files(slforge: Path, os_name: str) -> list[dict]:
    """Describe the installed host and native library, not the SDK export."""
    host = slforge / "host"
    nethost = slforge / NETHOST[os_name]
    for name in SLFORGE_REQUIRED_HOST_FILES:
        if not (host / name).is_file():
            raise SystemExit(f"SLForge host payload is incomplete: missing {name}")
    if not nethost.is_file():
        raise SystemExit("embedded SLForge nethost library is missing")
    paths = sorted([path for path in host.rglob("*") if path.is_file()] + [nethost])
    return [{"path": path.relative_to(slforge).as_posix(),
             "size": path.stat().st_size, "sha256": sha256(path)} for path in paths]


def require_runtime_rows(slforge: Path, metadata: dict, os_name: str) -> None:
    files = metadata.get("files")
    if not isinstance(files, list) or not all(isinstance(row, dict) for row in files):
        raise SystemExit("SLForge runtime manifest does not contain file rows")
    actual = runtime_files(slforge, os_name)
    listed = {row.get("path"): row for row in files}
    if len(listed) != len(files) or listed != {row["path"]: row for row in actual}:
        raise SystemExit("SLForge runtime manifest files or digests differ from the installed payload")


def project_runtime_manifest(metadata: dict, slforge: Path, os_name: str,
                             source_manifest_sha256: str) -> dict:
    """Project a build staging manifest onto the actual server-kit layout.

    SDK exports remain in the SDK kit, and the server installs nethost at
    the slforge root. Keep the original digests rather than re-authoring them.
    """
    if not isinstance(source_manifest_sha256, str) or not re.fullmatch(r"[0-9a-f]{64}", source_manifest_sha256):
        raise SystemExit("invalid SLForge source build manifest SHA-256")
    rid = RIDS[os_name]
    nethost_path = metadata["nethost"][rid]
    files = metadata.get("files")
    if not isinstance(files, list):
        raise SystemExit("SLForge build manifest does not contain file rows")
    projected = []
    for row in files:
        path = row["path"]
        if path.startswith("sdk/"):
            continue
        if path == nethost_path:
            path = NETHOST[os_name]
        projected.append({**row, "path": path})
    result = {**metadata, "schema": "slforge-server-runtime-manifest-1",
              "source_build_manifest_sha256": source_manifest_sha256,
              "nethost": {rid: NETHOST[os_name]}, "files": projected}
    require_runtime_rows(slforge, result, os_name)
    return result


def verify_packaged_slforge_config(stage: Path, os_name: str) -> None:
    """The portable package uses the host's default AppData managed scopes."""
    import tomllib

    example = stage / "slrusted.example.toml"
    try:
        settings = tomllib.loads(example.read_text(encoding="utf-8"))["slforge"]
    except (OSError, KeyError, ValueError) as error:
        raise SystemExit("missing or malformed packaged SLForge configuration") from error
    if (not isinstance(settings, dict) or settings.get("enabled") is not True or
            settings.get("host") != "slforge/host/SLForge.Host.Game.dll" or
            settings.get("nethost") != f"slforge/{NETHOST[os_name]}" or "plugins" in settings):
        raise SystemExit("packaged SLForge configuration must enable the host and use default AppData plugin scopes")
    bundled = (stage / private_runtime.ROOT).is_dir()
    if bundled and settings.get("dotnet_root") != private_runtime.ROOT:
        raise SystemExit("private runtime package must explicitly select its bundled .NET root")
    if not bundled and "dotnet_root" in settings:
        raise SystemExit("installed-runtime package must not select a private .NET root")

def verify_embedded_runtime(stage: Path, manifest: dict, os_name: str,
                            archive: Path | None = None) -> None:
    """Verify the embedded runtime's own provenance and complete file inventory."""
    runtime = manifest.get("slforge", {})
    slforge = stage / "slforge"
    rid, nethost = RIDS[os_name], NETHOST[os_name]
    if not runtime.get("included"):
        raise SystemExit("server kit does not embed the SLForge runtime")
    if runtime.get("git_commit") != manifest.get("git_commit") or runtime.get("product_version") != manifest.get("product_version"):
        raise SystemExit("embedded SLForge runtime revision/version differs from the server")
    if not isinstance(runtime.get("abi"), dict):
        raise SystemExit("server kit does not record the SLForge ABI contract")
    expected = {"host", "payload-manifest.json", "plugins", nethost}
    private = runtime.get("private_dotnet")
    if "private_dotnet" in runtime:
        if not isinstance(private, dict):
            raise SystemExit("invalid private runtime server receipt")
        expected.update({"dotnet", "dotnet-manifest.json"})
    if not slforge.is_dir() or {entry.name for entry in slforge.iterdir()} != expected:
        raise SystemExit("unexpected slforge payload layout")
    payload_manifest = slforge / "payload-manifest.json"
    if (runtime.get("payload_manifest") != "slforge/payload-manifest.json" or
            sha256(payload_manifest) != runtime.get("payload_manifest_sha256")):
        raise SystemExit("embedded SLForge payload manifest digest differs")
    payload = json.loads(payload_manifest.read_text(encoding="utf-8-sig"))
    if payload.get("schema") != "slforge-server-runtime-manifest-1":
        raise SystemExit("unsupported embedded SLForge runtime manifest schema")
    source_digest = payload.get("source_build_manifest_sha256")
    if (not isinstance(source_digest, str) or not re.fullmatch(r"[0-9a-f]{64}", source_digest)
            or source_digest != runtime.get("source_build_manifest_sha256")):
        raise SystemExit("embedded SLForge source build manifest digest differs or is invalid")
    for key in ("git_commit", "product_version", "abi", "runtime"):
        if payload.get(key) != runtime.get(key):
            raise SystemExit(f"embedded SLForge {key} differs from the server manifest")
    if (payload.get("target") != rid or payload.get("nethost") != {rid: nethost} or
            payload.get("host_entry") != "host/SLForge.Host.Game.dll" or
            runtime.get("nethost") != f"slforge/{nethost}" or
            runtime.get("host_entry") != "slforge/host/SLForge.Host.Game.dll"):
        raise SystemExit("embedded SLForge runtime target or entry points differ")
    require_runtime_rows(slforge, payload, os_name)
    if payload.get("runtime") != read_component_runtime(slforge / "host"):
        raise SystemExit("embedded runtime manifest differs from the SLForge component runtimeconfig")
    if private is not None:
        private_runtime.verify_runtime(stage, private, rid,
                                       payload["runtime"]["required_runtime"]["version"], archive)
    if runtime.get("host_file_count") != len(payload["files"]) - 1:
        raise SystemExit("embedded SLForge host file count differs")
    plugins = slforge / "plugins"
    if not plugins.is_dir() or {path.name for path in plugins.iterdir()} != {"README.md"} or not (plugins / "README.md").is_file():
        raise SystemExit("SLForge plugin directory must contain only the installation marker")

def write_json(path: Path, value: dict) -> None:
    with path.open("x", encoding="utf-8", newline="\n") as f:
        json.dump(value, f, indent=2, sort_keys=True)
        f.write("\n")


def stage_dependency_notices(stage: Path, metadata: dict, server_id: str) -> None:
    dependencies = {node["id"]: node["dependencies"] for node in metadata["resolve"]["nodes"]}
    pending = [server_id]
    reachable = set()
    while pending:
        package_id = pending.pop()
        if package_id not in reachable:
            reachable.add(package_id)
            pending.extend(dependencies[package_id])
    notices = stage / "THIRD-PARTY-NOTICES"
    notices.mkdir()
    summary = []
    for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
        if package["id"] not in reachable or not package["source"]:
            continue
        name = f'{package["name"]}-{package["version"]}'
        folder = Path(package["manifest_path"]).parent
        declared = package["license_file"]
        files = {
            entry for entry in folder.iterdir()
            if entry.is_file()
            and re.match(r"^(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)(?:$|[-_.])",
                         entry.name, re.IGNORECASE)
        }
        if declared:
            files.add(folder / declared)
        summary.append(f'{name}: {package["license"] or declared or "see upstream package"}')
        for source in sorted(files):
            copy_file(source, notices / name / source.name)
    (notices / "INDEX.txt").write_text("\n".join(summary) + "\n", encoding="utf-8", newline="\n")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(ROOT / "dist"))
    ap.add_argument("--skip-build", action="store_true")
    ap.add_argument("--core-only", action="store_true",
                    help="explicitly build a legacy core-only archive without the SLForge runtime")
    ap.add_argument("--slforge-payload", type=Path,
                    help="staging directory produced by tools/build/slforge_build.py")
    ap.add_argument("--private-runtime-archive", type=Path,
                    help="opt-in verified official .NET runtime ZIP/tar.gz for this RID")
    ap.add_argument("--private-runtime-receipt", type=Path,
                    help="owner-provided verified publisher SHA-512 receipt JSON")
    ap.add_argument("--features", default="rapier-parallel",
                    help="cargo features for the accepted server build (default: rapier-parallel)")
    ap.add_argument("--offline", action="store_true", help="build with the local Cargo cache only")
    args = ap.parse_args()
    if bool(args.private_runtime_archive) != bool(args.private_runtime_receipt):
        ap.error("--private-runtime-archive and --private-runtime-receipt must be supplied together")
    if args.private_runtime_archive and (args.core_only or not args.slforge_payload):
        ap.error("private .NET runtime requires the unified SLForge payload")

    head = git_head()
    require_clean_source(head)
    epoch = source_epoch()
    out = validate_output(Path(args.out))
    system = platform.system()
    if system not in PLATFORMS or platform.machine().lower() not in ("amd64", "x86_64"):
        raise SystemExit("release packaging requires a supported native x86_64 host")
    os_name, target, suffix = PLATFORMS[system]
    private_input = None
    if args.private_runtime_archive:
        private_input = private_runtime.validate_archive_input(
            args.private_runtime_archive, args.private_runtime_receipt, RIDS[os_name])
        private_runtime.require_framework(private_input.identity, "8.0.0")
    if run("rustc", "-vV").splitlines().count(f"host: {target}") != 1:
        raise SystemExit(f"expected a native Rust toolchain for {target}")
    build = ["cargo", "build", "--locked", "--release", "-p", "slrusted", "--jobs", "2"]
    if args.offline:
        build.append("--offline")
    if args.features:
        build.extend(["--features", args.features])
    if not args.skip_build:
        subprocess.check_call(build, cwd=ROOT)
    fixture_gate = require_release_fixtures()
    require_clean_source(head)
    if not args.slforge_payload and not args.core_only:
        raise SystemExit("a unified server kit requires --slforge-payload; "
                         "pass --core-only to explicitly build a legacy core-only archive")
    metadata = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1",
                              "--filter-platform", target))
    server = next(p for p in metadata["packages"] if p["name"] == "slrusted")
    pkg_version = server["version"]
    product_version = PRODUCT_VERSION_FILE.read_text(encoding="utf-8").strip()
    if product_version != pkg_version:
        raise SystemExit(f"VERSION ({product_version}) differs from the Cargo workspace "
                         f"package version ({pkg_version})")
    payload_metadata = host_payload = nethost_path = None
    if args.slforge_payload:
        payload_metadata, host_payload, nethost_path = load_slforge_payload(
            args.slforge_payload.resolve(), head, pkg_version, target, os_name)
    binary = Path(metadata["target_directory"]) / "release" / binary_name()
    version = subprocess.check_output([binary, "--version"], text=True).strip()
    if version != f"slrusted {pkg_version} ({head})":
        raise SystemExit("release binary version or Git commit does not match the clean checkout")
    timestamp = datetime.fromtimestamp(epoch, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    name = f"SLRusted-v{pkg_version}-{os_name}-x86_64"
    if args.skip_build:
        name += "-unverified"
    archive = out / (name + suffix)
    sidecar = out / (name + ".json")
    for path in (archive, sidecar):
        if path.exists() or path.is_symlink():
            raise SystemExit(f"refusing to overwrite an existing artifact: {path}")

    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        copy_file(binary, stage / binary_name())
        launchers = ("start-server.cmd",) if system == "Windows" else ("start-server.sh", "slrusted.service")
        for filename in (*launchers, "LICENSE-NOTICE.txt"):
            copy_file(DIST_FILES / filename, stage / filename)
        example = (DIST_FILES / "slrusted.example.toml").read_text(encoding="utf-8")
        nethost_name = NETHOST[os_name]
        example = example.replace("@NETHOST@", nethost_name)
        if payload_metadata is None:
            example = example.replace("enabled = true", "enabled = false")
        if private_input is not None:
            example = example.replace("Requires an installed x64 .NET 8 runtime for this package.",
                                      "Uses the explicitly bundled x64 .NET 8 runtime.")
            example = example.replace(f'nethost = "slforge/{nethost_name}"',
                                      f'nethost = "slforge/{nethost_name}"\ndotnet_root = "{private_runtime.ROOT}"')
        (stage / "slrusted.example.toml").write_text(example, encoding="utf-8", newline="\n")
        copy_file(ROOT / "CHANGELOG.md", stage / "CHANGELOG.md")
        for doc in RELEASE_DOCS:
            copy_file(DIST_FILES / doc, stage / doc)
        stage_dependency_notices(stage, metadata, server["id"])
        manifest = {
            "version": pkg_version,
            "product_version": product_version,
            "git_commit": head,
            "target": target,
            "source_date_utc": timestamp,
            "rust": run("rustc", "--version"),
            "build_method": "existing_binary_unverified" if args.skip_build else "cargo_build_locked",
            "fixture_gate": {
                "mode": os.environ.get("SLRUSTED_RELEASE_FIXTURE_PREFLIGHT", ""),
                "result": fixture_gate,
                "strict_release_workspace_fixtures": "PASS" if fixture_gate == "strict-preflight-passed" else "NOT RUN",
            },
            "binary": {"name": binary.name, "size": binary.stat().st_size,
                       "sha256": sha256(stage / binary_name())},
            "slforge": {"included": payload_metadata is not None},
        }
        if payload_metadata is not None:
            slforge = stage / "slforge"
            host_files = copy_tree(host_payload, slforge / "host")
            copy_file(nethost_path, slforge / nethost_name)
            source_manifest = args.slforge_payload.resolve() / "manifest.json"
            runtime_manifest = project_runtime_manifest(
                payload_metadata, slforge, os_name, sha256(source_manifest))
            write_json(slforge / "payload-manifest.json", runtime_manifest)
            (slforge / "plugins").mkdir(parents=True, exist_ok=True)
            (slforge / "plugins" / "README.md").write_text(
                "# SLForge plugins\n\n"
                "This directory is documentation only, not a managed plugin scope.\n"
                "For the default launcher, install plugin packages (plugin.json + assemblies)\n"
                "in AppData/SLForge/plugins/global or AppData/SLForge/plugins/<port>.\n"
                "With a custom app data directory, use its SLForge/plugins scopes instead.\n"
                "No plugins are shipped in a fresh server kit.\n",
                encoding="utf-8", newline="\n",
            )
            manifest["slforge"] = {
                "included": True,
                "product_version": payload_metadata["product_version"],
                "git_commit": payload_metadata["git_commit"],
                "host_entry": "slforge/host/SLForge.Host.Game.dll",
                "nethost": f"slforge/{nethost_name}",
                "abi": payload_metadata["abi"],
                "payload_manifest": "slforge/payload-manifest.json",
                "payload_manifest_sha256": sha256(slforge / "payload-manifest.json"),
                "source_build_manifest_sha256": runtime_manifest["source_build_manifest_sha256"],
                "host_file_count": host_files,
                "runtime": payload_metadata.get("runtime", {}),
            }
            if private_input is not None:
                manifest["slforge"]["private_dotnet"] = private_runtime.stage_runtime(
                    private_input, stage, runtime_manifest["runtime"]["required_runtime"]["version"])
            verify_embedded_runtime(stage, manifest, os_name)
            verify_packaged_slforge_config(stage, os_name)
        write_json(stage / "release-manifest.json", manifest)
        (stage / "REQUIRED-LOCAL-FILES.txt").write_text(
            "Supply the matching trusted local files (see INSTALLATION.md).\n"
            "Keep them private:\n\n"
            + "\n".join(REQUIRED_LOCAL_FILES)
            + "\n", encoding="utf-8", newline="\n"
        )
        require_clean_source(head)
        write_archive(stage, archive, epoch)
        manifest["archive"] = {"name": archive.name, "size": archive.stat().st_size,
                               "sha256": sha256(archive)}
        write_json(sidecar, manifest)
        print(f"packaged {archive}")
        print(f"sha256   {manifest['archive']['sha256']}")


if __name__ == "__main__":
    main()
