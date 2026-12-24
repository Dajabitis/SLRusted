"""Opt-in, locally supplied Microsoft .NET runtime archive custody for server kits.

The managed component remains FDD. No downloads or globally installed runtime
are consulted here. The owner supplies a previously verified publisher receipt;
we bind its expected SHA-512 to the exact archive and every staged regular file.
"""
from __future__ import annotations

import hashlib
import json
import re
import stat
import tarfile
import zipfile
from dataclasses import dataclass
from pathlib import Path
from typing import BinaryIO

ROOT = "slforge/dotnet"
MANIFEST = "slforge/dotnet-manifest.json"
SCHEMA = "slforge-private-dotnet-manifest-1"
PUBLISHER = "https://builds.dotnet.microsoft.com/dotnet"
MAX_ARCHIVE_BYTES = 128 * 1024 * 1024
MAX_TOTAL_BYTES = 512 * 1024 * 1024
MAX_FILE_BYTES = 128 * 1024 * 1024
MAX_MEMBERS = 4096


def fail(message: str) -> None:
    raise SystemExit(f"private .NET runtime: {message}")


def version_parts(version: str) -> tuple[int, int, int]:
    if not isinstance(version, str) or not re.fullmatch(r"\d{1,3}\.\d{1,3}\.\d{1,4}", version):
        fail("invalid stable runtime version")
    return tuple(map(int, version.split(".")))


def expected_name(version: str, rid: str) -> str:
    version_parts(version)
    if rid not in ("win-x64", "linux-x64"):
        fail("unsupported runtime RID")
    return f"dotnet-runtime-{version}-{rid}" + (".zip" if rid == "win-x64" else ".tar.gz")


def digest(value: object, size: int) -> str:
    if not isinstance(value, str) or not re.fullmatch(rf"[0-9a-fA-F]{{{size}}}", value):
        fail("invalid archive or receipt digest")
    return value.lower()


def regular(path: Path) -> bool:
    return path.is_file() and not path.is_symlink()


def load_json(path: Path, limit: int = 1024 * 1024) -> tuple[dict, str]:
    if not regular(path) or path.stat().st_size > limit:
        fail(f"missing, unsafe or oversized receipt: {path.name}")
    raw = path.read_bytes()
    def no_duplicates(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                fail("duplicate receipt key")
            result[key] = value
        return result
    try:
        value = json.loads(raw.decode("utf-8-sig"), object_pairs_hook=no_duplicates)
    except (UnicodeError, ValueError):
        fail("malformed receipt JSON")
    if not isinstance(value, dict):
        fail("receipt must be a JSON object")
    return value, hashlib.sha256(raw).hexdigest()


def hashes(handle: BinaryIO) -> tuple[str, str, int]:
    first, second = hashlib.sha512(), hashlib.sha256()
    handle.seek(0)
    count = 0
    for chunk in iter(lambda: handle.read(1 << 20), b""):
        count += len(chunk)
        if count > MAX_ARCHIVE_BYTES:
            fail("oversized runtime archive")
        first.update(chunk)
        second.update(chunk)
    handle.seek(0)
    return first.hexdigest(), second.hexdigest(), count


@dataclass(frozen=True)
class RuntimeArchive:
    path: Path
    identity: dict


def validate_identity(row: dict, rid: str) -> None:
    if row.get("rid") != rid or row.get("root") != ROOT or row.get("schema") != SCHEMA:
        fail("invalid runtime RID, root or manifest schema")
    version = row.get("version")
    name = expected_name(version, rid)
    if (row.get("archive_name") != name or row.get("source") != f"{PUBLISHER}/Runtime/{version}/{name}"
            or row.get("publisher_checksum") != f"{PUBLISHER}/checksums/{version}-sha.txt"):
        fail("archive identity differs from official Microsoft runtime/receipt URLs")
    if type(row.get("archive_bytes")) is not int or not 0 < row["archive_bytes"] <= MAX_ARCHIVE_BYTES:
        fail("invalid runtime archive size")
    for key, size in (("archive_sha512", 128), ("archive_sha256", 64), ("source_receipt_sha256", 64)):
        if row.get(key) != digest(row.get(key), size):
            fail("runtime digest must be canonical lowercase hex")


def validate_archive_input(archive: Path, receipt: Path, rid: str) -> RuntimeArchive:
    supplied, receipt_sha = load_json(receipt, 16 * 1024)
    sha512 = digest(supplied.get("expected_sha512"), 128)
    sha256 = digest(supplied.get("sha256"), 64)
    if sha512 != digest(supplied.get("actual_sha512"), 128):
        fail("publisher and prior receipt hashes differ")
    identity = {"schema": SCHEMA, "root": ROOT, "rid": rid, "version": supplied.get("version"),
                "archive_name": supplied.get("name"), "archive_bytes": supplied.get("bytes"),
                "archive_sha512": sha512, "archive_sha256": sha256,
                "source": supplied.get("source"), "publisher_checksum": supplied.get("publisher_checksum"),
                "source_receipt_sha256": receipt_sha}
    validate_identity(identity, rid)
    if archive.name != identity["archive_name"] or not regular(archive):
        fail("runtime archive name or file type differs from receipt")
    with archive.open("rb") as handle:
        require_archive_hash(handle, identity)
    return RuntimeArchive(archive.resolve(), identity)


def require_archive_hash(handle: BinaryIO, identity: dict) -> None:
    if hashes(handle) != (identity["archive_sha512"], identity["archive_sha256"], identity["archive_bytes"]):
        fail("archive digest or size differs from publisher receipt")


def require_framework(identity: dict, required_version: str) -> None:
    bundled, required = version_parts(identity["version"]), version_parts(required_version)
    if bundled[:2] != required[:2] or bundled < required:
        fail("bundled runtime does not satisfy the component's framework requirement")


def normalized_path(name: str, directory: bool, identity: dict) -> str:
    if directory and name in (".", "./"):
        return ""
    relative = name.removeprefix("./")
    if directory:
        relative = relative.removesuffix("/")
    parts = relative.split("/")
    if any(not re.fullmatch(r"[A-Za-z0-9._+-]+", part) or part in (".", "..")
           or part.endswith(".") or re.fullmatch(r"(?i)(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\..*)?", part)
           for part in parts):
        fail("unsafe runtime archive member path")
    version = identity["version"]
    roots = (f"host/fxr/{version}", f"shared/Microsoft.NETCore.App/{version}")
    launcher = "dotnet.exe" if identity["rid"] == "win-x64" else "dotnet"
    if directory:
        if not any(root == relative or root.startswith(relative + "/") for root in roots):
            fail(f"unexpected runtime directory: {relative}")
    elif relative not in (launcher, "LICENSE.txt", "ThirdPartyNotices.txt") and not any(
            relative.startswith(root + "/") and len(parts) == 4 for root in roots):
        fail(f"unexpected runtime file or version: {relative}")
    return relative


def required_paths(identity: dict) -> set[str]:
    version = identity["version"]
    windows = identity["rid"] == "win-x64"
    native = ("hostfxr.dll", "hostpolicy.dll", "coreclr.dll") if windows else (
        "libhostfxr.so", "libhostpolicy.so", "libcoreclr.so")
    shared = f"shared/Microsoft.NETCore.App/{version}"
    return {"dotnet.exe" if windows else "dotnet", "LICENSE.txt", "ThirdPartyNotices.txt",
            f"host/fxr/{version}/{native[0]}", f"{shared}/{native[1]}", f"{shared}/{native[2]}",
            f"{shared}/System.Private.CoreLib.dll", f"{shared}/Microsoft.NETCore.App.deps.json",
            f"{shared}/Microsoft.NETCore.App.runtimeconfig.json"}


def file_row(path: Path, relative: str, mode: int) -> dict:
    h = hashlib.sha256()
    size = 0
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
            size += len(chunk)
            if size > MAX_FILE_BYTES:
                fail("oversized staged runtime file")
    return {"path": relative, "size": size, "sha256": h.hexdigest(), "mode": mode}


def stage_runtime(source: RuntimeArchive, stage: Path, required_version: str) -> dict:
    identity = source.identity
    require_framework(identity, required_version)
    destination = stage / ROOT
    destination.mkdir(parents=True, exist_ok=False)
    rows = []
    seen: set[str] = set()
    total = 0
    def admit(name: str, directory: bool, mode: int, size: int, handle) -> None:
        nonlocal total
        relative = normalized_path(name, directory, identity)
        key = relative.casefold()
        if key in seen or len(seen) >= MAX_MEMBERS:
            fail("duplicate or excessive runtime archive members")
        seen.add(key)
        if directory:
            if size or mode != 0o755:
                fail("unsupported runtime directory attributes")
            return
        if mode not in (0o644, 0o755) or type(size) is not int or not 0 < size <= MAX_FILE_BYTES:
            fail("unsupported runtime file attributes or size")
        total += size
        if total > MAX_TOTAL_BYTES or handle is None:
            fail("runtime archive exceeds size limit or lacks regular file data")
        path = destination / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as output:
            remaining = size
            while remaining:
                chunk = handle.read(min(remaining, 1 << 20))
                if not chunk:
                    fail("runtime file is truncated")
                output.write(chunk)
                remaining -= len(chunk)
            if handle.read(1):
                fail("runtime file exceeds the declared size")
        path.chmod(mode)
        rows.append(file_row(path, relative, mode))

    if not regular(source.path):
        fail("runtime archive became non-regular after preflight")
    with source.path.open("rb") as handle:
        require_archive_hash(handle, identity)
        if identity["rid"] == "win-x64":
            with zipfile.ZipFile(handle) as archive:
                if len(archive.infolist()) > MAX_MEMBERS:
                    fail("excessive runtime ZIP members")
                for member in archive.infolist():
                    mode = stat.S_IFMT(member.external_attr >> 16)
                    directory = member.is_dir()
                    if (mode not in (0, stat.S_IFDIR if directory else stat.S_IFREG)
                            or member.external_attr & 0x400 or member.flag_bits & 1):
                        fail("non-regular, linked or encrypted runtime ZIP member")
                    if directory:
                        admit(member.filename, True, 0o755, member.file_size, None)
                    else:
                        with archive.open(member) as content:
                            admit(member.filename, False, 0o644, member.file_size, content)
        else:
            with tarfile.open(fileobj=handle, mode="r:gz") as archive:
                for member in archive:
                    if member.isdir():
                        admit(member.name, True, member.mode, member.size, None)
                    elif member.isfile():
                        with archive.extractfile(member) as content:
                            admit(member.name, False, member.mode, member.size, content)
                    else:
                        fail("non-regular or linked runtime tar member")
        require_archive_hash(handle, identity)
    manifest = {**identity, "files": sorted(rows, key=lambda row: row["path"])}
    path = stage / MANIFEST
    with path.open("x", encoding="utf-8", newline="\n") as output:
        json.dump(manifest, output, indent=2, sort_keys=True)
        output.write("\n")
    summary = {**identity, "manifest": MANIFEST, "manifest_sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
    verify_runtime(stage, summary, identity["rid"], required_version)
    return summary


def verified_rows(manifest: dict, rid: str) -> dict[str, dict]:
    validate_identity(manifest, rid)
    rows = manifest.get("files")
    if not isinstance(rows, list) or not 0 < len(rows) <= MAX_MEMBERS:
        fail("missing or excessive private runtime file inventory")
    result = {}
    seen = set()
    total = 0
    for row in rows:
        if not isinstance(row, dict) or set(row) != {"path", "size", "sha256", "mode"}:
            fail("invalid runtime file inventory row")
        path = row["path"]
        if not isinstance(path, str) or normalized_path(path, False, manifest) != path or path.casefold() in seen:
            fail("duplicate or unsafe runtime file inventory path")
        if row["mode"] not in (0o644, 0o755) or (rid == "win-x64" and row["mode"] != 0o644):
            fail("unexpected runtime file mode")
        if type(row["size"]) is not int or not 0 < row["size"] <= MAX_FILE_BYTES or digest(row["sha256"], 64) != row["sha256"]:
            fail("invalid runtime file size or digest")
        total += row["size"]
        seen.add(path.casefold())
        result[path] = row
    if total > MAX_TOTAL_BYTES or required_paths(manifest) - result.keys():
        fail("missing required private runtime files or invalid total size")
    if rid == "linux-x64" and result["dotnet"]["mode"] != 0o755:
        fail("Linux private runtime launcher is not executable")
    return result


def archive_file_modes(stage: Path) -> dict[str, int]:
    path = stage / MANIFEST
    if not path.exists():
        return {}
    manifest, _ = load_json(path)
    return {f"{ROOT}/{relative}": row["mode"] for relative, row in
            verified_rows(manifest, manifest.get("rid")).items()}


def verify_runtime(stage: Path, summary: dict, rid: str, required_version: str,
                   archive: Path | None = None) -> None:
    manifest, manifest_sha = load_json(stage / MANIFEST)
    expected = {key: value for key, value in manifest.items() if key != "files"}
    if summary != {**expected, "manifest": MANIFEST, "manifest_sha256": manifest_sha}:
        fail("private runtime manifest differs from server receipt")
    rows = verified_rows(manifest, rid)
    require_framework(manifest, required_version)
    root = stage / ROOT
    if root.is_symlink() or not root.is_dir():
        fail("missing or unsafe bundled runtime root")
    actual = {}
    for path in root.rglob("*"):
        relative = path.relative_to(root).as_posix()
        if path.is_symlink():
            fail("symbolic link in bundled runtime")
        if path.is_dir():
            normalized_path(relative, True, manifest)
            continue
        if not regular(path) or relative not in rows:
            fail("unlisted or non-regular file in bundled runtime")
        actual[relative] = file_row(path, relative, rows[relative]["mode"])
    if actual != rows:
        fail("runtime inventory files, sizes or digests differ")
    if archive is not None:
        prefix = f"{stage.name}/{ROOT}/"
        if rid == "linux-x64":
            with tarfile.open(archive, "r:gz") as bundle:
                modes = {member.name[len(prefix):]: member.mode for member in bundle
                         if member.name.startswith(prefix)}
        else:
            with zipfile.ZipFile(archive) as bundle:
                modes = {member.filename[len(prefix):]: (member.external_attr >> 16) & 0o777
                         for member in bundle.infolist() if member.filename.startswith(prefix)}
        if modes != {relative: row["mode"] for relative, row in rows.items()}:
            fail("private runtime archive modes differ from publisher inventory")
