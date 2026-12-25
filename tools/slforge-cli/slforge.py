#!/usr/bin/env python3
"""SLForge developer CLI (DX-01).

Python 3 standard-library only.  The authoritative invocation is:

    python tools/slforge-cli/slforge.py <command> [options]

Commands: new, build, pack, validate, doctor, info.

The CLI never loads or executes plugin assemblies and never invents runtime
features.  Rust plugins are statically linked and are not dynamically
packaged.  A .sfpkg is a distribution-only ZIP; the current host installs the
extracted sibling layout (entry DLL + plugin.json in one directory).
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import unicodedata
import zipfile
from dataclasses import dataclass, field
from xml.sax.saxutils import escape as xml_escape
from pathlib import Path
from typing import Any, Iterable, Mapping, Sequence

CLI_NAME = "slforge"
CLI_VERSION = "0.1.0"
MANIFEST_API_VERSION = 2
MANIFEST_FIELDS = (
    "id",
    "entryAssembly",
    "entryType",
    "apiVersion",
    "dependencies",
    "sharedAssemblies",
)
MANIFEST_REQUIRED = ("id", "entryAssembly", "entryType", "apiVersion")
MANIFEST_LEAF = "plugin.json"
MANIFEST_MAX_BYTES = 64 * 1024
SUPPORTED_PLACEHOLDERS = (
    "PLUGIN_ID",
    "PLUGIN_NAME",
    "ROOT_NAMESPACE",
    "ENTRY_TYPE",
    "SDK_PROJECT",
)
TEMPLATE_FIELDS = (
    "schemaVersion",
    "id",
    "title",
    "description",
    "category",
    "status",
    "prompt",
    "placeholders",
    "notes",
)
TEMPLATE_REQUIRED = (
    "schemaVersion",
    "id",
    "title",
    "description",
    "category",
    "status",
    "prompt",
    "placeholders",
)
TEMPLATE_STATUSES = ("ready", "proposed")
SFPKG_SUFFIX = ".sfpkg"
ZIP_FIXED_DATE = (1980, 1, 1, 0, 0, 0)
ZIP_FILE_MODE = 0o100644

EXIT_OK = 0
EXIT_FAILURE = 1
EXIT_USAGE = 2
EXIT_UNAVAILABLE = 3

# Keep the tool's own writes and reads bounded.
MAX_ARCHIVE_ENTRIES = 4096
PLACEHOLDER_RE = re.compile(r"\{\{([A-Z][A-Z0-9_]*)\}\}")
SOURCES = {
    "manifest": "slforge/PackageModel/PackageManifest.cs",
    "sidecar": "slforge/greenfield/SLForge.Host.Packages/SidecarPackages.cs",
    "manifestTool": "slforge/SLForge.ManifestTool/GeneratePluginManifest.cs",
}


class CliError(Exception):
    """A controlled failure with a stable exit code and optional details."""

    def __init__(self, message: str, code: int = EXIT_FAILURE, details: Any = None):
        super().__init__(message)
        self.message = message
        self.code = code
        self.details = details


@dataclass
class Report:
    ok: bool = True
    errors: list[dict[str, str]] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)

    def error(self, code: str, message: str) -> None:
        self.errors.append({"code": code, "message": message})
        self.ok = False

    def warn(self, message: str) -> None:
        self.warnings.append(message)

    def extend(self, other: "Report") -> None:
        self.errors.extend(other.errors)
        self.warnings.extend(other.warnings)
        if other.errors:
            self.ok = False


# ---------------------------------------------------------------------------
# Generic path helpers
# ---------------------------------------------------------------------------


def repo_root() -> Path:
    return Path(__file__).resolve().parents[2]


def default_templates_root() -> Path:
    return repo_root() / "templates" / "plugins"


def default_sdk_project() -> Path:
    return repo_root() / "slforge" / "SLForge.SDK" / "SLForge.SDK.csproj"


def is_within(child: Path, parent: Path) -> bool:
    """True when resolved *child* is *parent* or lies beneath it."""
    try:
        child.resolve().relative_to(parent.resolve())
        return True
    except ValueError:
        return False


def is_link(path: Path) -> bool:
    try:
        return path.is_symlink()
    except OSError:
        return True


def is_windows_reserved(name: str) -> bool:
    stem = name.split(".", 1)[0].rstrip(" .").upper()
    if stem in {"CON", "PRN", "AUX", "NUL"}:
        return True
    return len(stem) == 4 and stem[:3] in {"COM", "LPT"} and stem[3] in "123456789"


def archive_name_problems(name: str, *, flat: bool = True) -> list[str]:
    """Return stable problem codes for an unsafe or unsupported entry name."""
    problems: list[str] = []
    if name == "":
        return ["ENTRY_EMPTY_NAME"]
    if "\x00" in name:
        problems.append("ENTRY_NUL")
    if "/" in name or "\\" in name:
        if flat:
            # Any separator is a nested path; separators are also how traversal
            # and absolute paths appear, so keep the rejection explicit.
            if name.startswith(("/", "\\")) or re.match(r"^[A-Za-z]:", name):
                problems.append("ENTRY_ABSOLUTE_PATH")
            parts = re.split(r"[/\\]", name)
            if any(part == ".." for part in parts):
                problems.append("ENTRY_PATH_TRAVERSAL")
            problems.append("ENTRY_NESTED_PATH")
        else:
            if name.startswith(("/", "\\")) or re.match(r"^[A-Za-z]:", name):
                problems.append("ENTRY_ABSOLUTE_PATH")
            if any(part == ".." for part in re.split(r"[/\\]", name)):
                problems.append("ENTRY_PATH_TRAVERSAL")
            problems.append("ENTRY_NESTED_PATH")
    if name in (".", ".."):
        problems.append("ENTRY_PATH_TRAVERSAL")
    if re.match(r"^[A-Za-z]:", name):
        problems.append("ENTRY_ABSOLUTE_PATH")
    if ":" in name:
        problems.append("ENTRY_DRIVE_OR_STREAM")
    if any(ord(ch) < 32 or ord(ch) == 127 for ch in name):
        problems.append("ENTRY_CONTROL_CHARACTER")
    if name != name.rstrip(" ."):
        problems.append("ENTRY_TRAILING_DOT_OR_SPACE")
    if is_windows_reserved(name):
        problems.append("ENTRY_RESERVED_DEVICE_NAME")
    return problems


def check_name_set(names: Sequence[str]) -> list[dict[str, str]]:
    """Validate a flat set of entry names for safety, duplicates and case collisions."""
    errors: list[dict[str, str]] = []
    seen: dict[str, str] = {}
    for name in names:
        for code in archive_name_problems(name):
            errors.append({"code": code, "message": f"Unsafe or unsupported entry name: {name!r}"})
        folded = name.casefold()
        if folded in seen:
            if seen[folded] == name:
                errors.append({"code": "ENTRY_DUPLICATE", "message": f"Duplicate archive entry: {name!r}"})
            else:
                errors.append(
                    {
                        "code": "ENTRY_CASE_COLLISION",
                        "message": f"Case-colliding archive entries: {seen[folded]!r} and {name!r}",
                    }
                )
        else:
            seen[folded] = name
    return errors


# ---------------------------------------------------------------------------
# Manifest validation (mirrors slforge/PackageModel/PackageManifest.cs)
# ---------------------------------------------------------------------------


def is_valid_plugin_id(value: Any) -> bool:
    """Mirror PackageManifest.IsValidId / slforge_inprocess::resources."""
    if not isinstance(value, str) or value in ("", ".", ".."):
        return False
    if len(value.encode("utf-8")) > 128:
        return False
    for ch in value:
        if ch.isspace() or unicodedata.category(ch) == "Cc" or ch in "/\\":
            return False
    return True


def is_valid_dll_name(value: Any) -> bool:
    """Mirror PackageManifest.IsDllName (plus the ManifestTool whitespace rule)."""
    if not isinstance(value, str) or not value.strip():
        return False
    if not value.lower().endswith(".dll"):
        return False
    if any(ch in value for ch in "/\\:"):
        return False
    if any(unicodedata.category(ch) == "Cc" for ch in value):
        return False
    return True


def _json_object_pairs_hook(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    # Mirror the host's no-"last property wins" case-insensitive duplicate guard.
    result: dict[str, Any] = {}
    seen: dict[str, str] = {}
    for key, value in pairs:
        folded = key.casefold()
        if folded in seen:
            raise ValueError(f"Duplicate JSON field (case-insensitive): {seen[folded]!r} / {key!r}")
        seen[folded] = key
        result[key] = value
    return result


@dataclass
class ManifestCheck:
    ok: bool = True
    manifest: dict[str, Any] | None = None
    errors: list[dict[str, str]] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)

    def error(self, code: str, message: str) -> None:
        self.ok = False
        self.errors.append({"code": code, "message": message})

    def warn(self, message: str) -> None:
        self.warnings.append(message)


def validate_manifest_bytes(data: bytes) -> ManifestCheck:
    """Validate UTF-8 plugin.json bytes against the current API 2 contract."""
    check = ManifestCheck()
    if len(data) > MANIFEST_MAX_BYTES:
        check.error("MANIFEST_TOO_LARGE", f"plugin.json exceeds {MANIFEST_MAX_BYTES} bytes.")
        return check
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError as exc:
        check.error("MANIFEST_INVALID_UTF8", f"plugin.json is not valid UTF-8: {exc}")
        return check
    try:
        parsed = json.loads(text, object_pairs_hook=_json_object_pairs_hook)
    except (json.JSONDecodeError, ValueError) as exc:
        check.error("MANIFEST_INVALID_JSON", f"plugin.json is not valid JSON: {exc}")
        return check
    if not isinstance(parsed, dict):
        check.error("MANIFEST_NOT_OBJECT", "plugin.json must contain a JSON object.")
        return check

    normalized: dict[str, Any] = {}
    canonical_by_lower = {name.lower(): name for name in MANIFEST_FIELDS}
    for key, value in parsed.items():
        canonical = canonical_by_lower.get(key.lower())
        if canonical is None:
            check.error(
                "MANIFEST_UNKNOWN_FIELD",
                f"Unknown manifest field {key!r}; API {MANIFEST_API_VERSION} has exactly: "
                + ", ".join(MANIFEST_FIELDS)
                + ".",
            )
            continue
        normalized[canonical] = value
    for required in MANIFEST_REQUIRED:
        if required not in normalized:
            check.error("MANIFEST_MISSING_FIELD", f"Manifest is missing required field {required!r}.")

    # Types and shape.
    id_value = normalized.get("id")
    if "id" in normalized and not isinstance(id_value, str):
        check.error("MANIFEST_INVALID_FIELD_TYPE", "'id' must be a string.")
        id_value = None
    entry_assembly = normalized.get("entryAssembly")
    if "entryAssembly" in normalized and not isinstance(entry_assembly, str):
        check.error("MANIFEST_INVALID_FIELD_TYPE", "'entryAssembly' must be a string.")
        entry_assembly = None
    entry_type = normalized.get("entryType")
    if "entryType" in normalized and not isinstance(entry_type, str):
        check.error("MANIFEST_INVALID_FIELD_TYPE", "'entryType' must be a string.")
        entry_type = None
    api_version = normalized.get("apiVersion")
    if "apiVersion" in normalized and (not isinstance(api_version, int) or isinstance(api_version, bool)):
        check.error("MANIFEST_INVALID_FIELD_TYPE", "'apiVersion' must be an integer.")
        api_version = None

    dependencies: list[str] = []
    if "dependencies" in normalized:
        raw = normalized["dependencies"]
        if raw is None:
            raw = []
        if not isinstance(raw, list) or not all(isinstance(item, str) for item in raw):
            check.error("MANIFEST_INVALID_FIELD_TYPE", "'dependencies' must be an array of strings (or null).")
        else:
            dependencies = list(raw)

    shared: list[str] = []
    if "sharedAssemblies" in normalized:
        raw = normalized["sharedAssemblies"]
        if raw is None:
            raw = []
        if not isinstance(raw, list) or not all(isinstance(item, str) for item in raw):
            check.error("MANIFEST_INVALID_FIELD_TYPE", "'sharedAssemblies' must be an array of strings (or null).")
        else:
            shared = list(raw)

    # Semantic rules from PackageManifest.Validate and the sidecar reader.
    if isinstance(id_value, str):
        if not is_valid_plugin_id(id_value):
            check.error(
                "MANIFEST_INVALID_ID",
                "Invalid plugin id: must be a short token (<=128 UTF-8 bytes, no whitespace/control, '/' or '\\', not '.' or '..').",
            )
    if isinstance(entry_assembly, str):
        if not entry_assembly.strip():
            check.error("MANIFEST_INVALID_ENTRY_ASSEMBLY", "'entryAssembly' must not be empty or whitespace.")
        elif not is_valid_dll_name(entry_assembly):
            check.error(
                "MANIFEST_INVALID_ENTRY_ASSEMBLY",
                "'entryAssembly' must be a DLL file leaf (no '/', '\\' or ':') ending in '.dll' (SidecarPackages.cs requirement).",
            )
    if isinstance(entry_type, str):
        if not entry_type.strip():
            check.error("MANIFEST_INVALID_ENTRY_TYPE", "'entryType' must be an exact, non-empty CLR type name.")
    if isinstance(api_version, int) and not isinstance(api_version, bool):
        if api_version != MANIFEST_API_VERSION:
            check.error(
                "MANIFEST_API_VERSION_UNSUPPORTED",
                f"Unsupported plugin API version {api_version}; this host requires API version "
                f"{MANIFEST_API_VERSION}. Recompile the plugin against the current SLForge SDK.",
            )
    if any(not is_valid_plugin_id(dep) for dep in dependencies):
        check.error("MANIFEST_INVALID_DEPENDENCY", "Every dependency must be a valid plugin id.")
    if len(set(dependencies)) != len(dependencies):
        check.error("MANIFEST_DUPLICATE_DEPENDENCY", "dependencies contains duplicate entries.")
    if isinstance(id_value, str) and id_value in dependencies:
        check.error("MANIFEST_SELF_DEPENDENCY", "A plugin must not list itself in dependencies (ManifestTool rule).")
    if any(not is_valid_dll_name(item) for item in shared):
        check.error(
            "MANIFEST_INVALID_SHARED_ASSEMBLY",
            "Each sharedAssemblies entry must be a DLL file leaf ending in '.dll' (no '/', '\\' or ':').",
        )
    folded_shared = [item.casefold() for item in shared]
    if len(set(folded_shared)) != len(folded_shared):
        check.error("MANIFEST_DUPLICATE_SHARED_ASSEMBLY", "sharedAssemblies contains duplicate entries (case-insensitive).")
    if any(item.casefold() == "slforge.sdk.dll" for item in shared):
        check.error(
            "MANIFEST_SHARED_SDK_RESERVED",
            "Do not list SLForge.SDK.dll in sharedAssemblies; the host supplies the SDK contract assembly.",
        )

    if check.ok:
        check.manifest = {
            "id": id_value,
            "entryAssembly": entry_assembly,
            "entryType": entry_type,
            "apiVersion": api_version,
            "dependencies": dependencies,
            "sharedAssemblies": shared,
        }
    return check


def validate_manifest_file(path: Path) -> ManifestCheck:
    if is_link(path):
        check = ManifestCheck()
        check.error("MANIFEST_SYMLINK", "plugin.json must be a regular file, not a symbolic link.")
        return check
    try:
        data = path.read_bytes()
    except OSError as exc:
        check = ManifestCheck()
        check.error("MANIFEST_UNREADABLE", f"Cannot read {path}: {exc}")
        return check
    return validate_manifest_bytes(data)


# ---------------------------------------------------------------------------
# Plugin directory inspection (read-only)
# ---------------------------------------------------------------------------


@dataclass
class DirectoryCheck:
    manifest_check: ManifestCheck
    names: list[str] = field(default_factory=list)
    errors: list[dict[str, str]] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return self.manifest_check.ok and not self.errors

    def error(self, code: str, message: str) -> None:
        self.errors.append({"code": code, "message": message})


def inspect_plugin_directory(directory: Path, *, manifest_only: bool = False) -> DirectoryCheck:
    """Static, read-only inspection of a flat plugin install directory."""
    if is_link(directory):
        check = DirectoryCheck(manifest_check=ManifestCheck())
        check.error("DIRECTORY_SYMLINK", "The plugin directory must not be a symbolic link.")
        return check
    if not directory.is_dir():
        check = DirectoryCheck(manifest_check=ManifestCheck())
        check.error("DIRECTORY_MISSING", f"Not a directory: {directory}")
        return check
    if manifest_only:
        manifest_path = directory / MANIFEST_LEAF
        if not manifest_path.is_file() or is_link(manifest_path):
            check = DirectoryCheck(manifest_check=ManifestCheck())
            check.error("MANIFEST_MISSING", "plugin.json is missing from the plugin directory.")
            return check
        return DirectoryCheck(manifest_check=validate_manifest_file(manifest_path))
    try:
        entries = sorted(os.scandir(directory), key=lambda e: e.name)
    except OSError as exc:
        check = DirectoryCheck(manifest_check=ManifestCheck())
        check.error("DIRECTORY_UNREADABLE", f"Cannot list {directory}: {exc}")
        return check

    names: list[str] = []
    errors: list[dict[str, str]] = []
    for entry in entries:
        try:
            if entry.is_symlink():
                errors.append({"code": "ENTRY_SYMLINK", "message": f"Symbolic link is not allowed in a plugin package: {entry.name!r}"})
            elif entry.is_dir(follow_symlinks=False):
                errors.append({"code": "ENTRY_NESTED_PATH", "message": f"Subdirectories are not allowed in a flat plugin package: {entry.name!r}"})
            elif not entry.is_file(follow_symlinks=False):
                errors.append({"code": "ENTRY_NOT_REGULAR_FILE", "message": f"Only regular files are allowed: {entry.name!r}"})
            else:
                # On Windows DirEntry.stat() can report st_nlink == 0, so use
                # os.stat on the path for a reliable link count.
                st = os.stat(entry.path, follow_symlinks=False)
                if st.st_nlink > 1:
                    errors.append(
                        {
                            "code": "ENTRY_HARDLINK",
                            "message": f"Hard-linked files are not allowed in a plugin package: {entry.name!r}",
                        }
                    )
                names.append(entry.name)
        except OSError as exc:
            errors.append({"code": "ENTRY_UNREADABLE", "message": f"Cannot stat {entry.name!r}: {exc}"})
    errors.extend(check_name_set(names))

    check = DirectoryCheck(manifest_check=ManifestCheck(), names=names, errors=errors)
    manifest_path = directory / MANIFEST_LEAF
    if MANIFEST_LEAF not in names:
        check.error("MANIFEST_MISSING", "plugin.json is missing from the plugin directory.")
        return check
    check.manifest_check = validate_manifest_file(manifest_path)
    if check.manifest_check.ok and check.manifest_check.manifest is not None:
        manifest = check.manifest_check.manifest
        actual = {name.casefold(): name for name in names}
        entry = manifest["entryAssembly"]
        if entry.casefold() not in actual:
            check.error("ENTRY_ASSEMBLY_MISSING", f"entryAssembly {entry!r} is not present next to plugin.json.")
        elif actual[entry.casefold()] != entry:
            check.error(
                "ENTRY_ASSEMBLY_CASE_MISMATCH",
                f"entryAssembly {entry!r} differs in case from the file {actual[entry.casefold()]!r}.",
            )
        for shared in manifest["sharedAssemblies"]:
            if shared.casefold() not in actual:
                check.warnings.append(
                    f"Declared shared assembly {shared!r} is not in this directory; "
                    "the host may resolve it from its dependency roots."
                )
    return check


# ---------------------------------------------------------------------------
# Command: validate
# ---------------------------------------------------------------------------


def _zip_entry_names(zf: zipfile.ZipFile) -> list[zipfile.ZipInfo]:
    infos = zf.infolist()
    if len(infos) > MAX_ARCHIVE_ENTRIES:
        raise CliError(f"Archive has too many entries ({len(infos)} > {MAX_ARCHIVE_ENTRIES}).")
    return infos


def inspect_sfpkg(path: Path) -> tuple[ManifestCheck, list[dict[str, str]], list[str]]:
    """Read-only structural inspection of a .sfpkg archive; never extracts."""
    errors: list[dict[str, str]] = []
    warnings: list[str] = []
    check = ManifestCheck()
    if is_link(path):
        errors.append({"code": "ARCHIVE_SYMLINK", "message": "Archive path must be a regular file, not a symbolic link."})
        return check, errors, warnings
    try:
        zf = zipfile.ZipFile(path, "r")
    except (OSError, zipfile.BadZipFile) as exc:
        errors.append({"code": "ARCHIVE_UNREADABLE", "message": f"Cannot open archive: {exc}"})
        return check, errors, warnings
    try:
        infos = _zip_entry_names(zf)
        names: list[str] = []
        casefold_names: dict[str, str] = {}
        for info in infos:
            name = info.filename
            mode = (info.external_attr >> 16) & 0xFFFF
            if info.is_dir() or name.endswith("/"):
                errors.append({"code": "ARCHIVE_DIRECTORY_ENTRY", "message": f"Directory entries are not expected: {name!r}"})
                continue
            if stat.S_ISLNK(mode):
                errors.append({"code": "ARCHIVE_SYMLINK_ENTRY", "message": f"Symbolic link entry rejected: {name!r}"})
                continue
            if info.flag_bits & 0x1:
                errors.append({"code": "ARCHIVE_ENCRYPTED", "message": f"Encrypted entry rejected: {name!r}"})
                continue
            for problem in archive_name_problems(name):
                errors.append({"code": problem, "message": f"Unsafe or unsupported archive entry: {name!r}"})
            folded = name.casefold()
            if folded in casefold_names:
                code = "ARCHIVE_DUPLICATE" if casefold_names[folded] == name else "ARCHIVE_CASE_COLLISION"
                errors.append({"code": code, "message": f"Duplicate/case-colliding archive entry: {name!r}"})
            else:
                casefold_names[folded] = name
            names.append(name)
        if MANIFEST_LEAF not in names:
            errors.append({"code": "MANIFEST_MISSING", "message": "plugin.json is missing from the archive."})
            return check, errors, warnings
        try:
            raw = zf.read(MANIFEST_LEAF)
        except (KeyError, OSError, RuntimeError, zipfile.BadZipFile) as exc:
            errors.append({"code": "MANIFEST_UNREADABLE", "message": f"Cannot read plugin.json from archive: {exc}"})
            return check, errors, warnings
        check = validate_manifest_bytes(raw)
        if check.ok and check.manifest is not None:
            entry = check.manifest["entryAssembly"]
            folded = {name.casefold(): name for name in names}
            if entry.casefold() not in folded:
                errors.append({"code": "ENTRY_ASSEMBLY_MISSING", "message": f"entryAssembly {entry!r} is not present in the archive."})
            elif folded[entry.casefold()] != entry:
                errors.append({"code": "ENTRY_ASSEMBLY_CASE_MISMATCH", "message": f"entryAssembly {entry!r} differs in case from {folded[entry.casefold()]!r}."})
            for shared in check.manifest["sharedAssemblies"]:
                if shared.casefold() not in folded:
                    warnings.append(f"Declared shared assembly {shared!r} is not in the archive; the host may resolve it from its dependency roots.")
        return check, errors, warnings
    except (zipfile.BadZipFile, OSError, RuntimeError, NotImplementedError) as exc:
        errors.append({"code": "ARCHIVE_INVALID", "message": f"Invalid archive: {exc}"})
        return check, errors, warnings
    finally:
        zf.close()


def cmd_validate(args: argparse.Namespace) -> tuple[int, dict[str, Any]]:
    target = Path(args.target)
    result: dict[str, Any] = {"target": str(target), "kind": None}
    if not target.exists():
        raise CliError(f"Target does not exist: {target}")
    if target.is_dir():
        result["kind"] = "plugin-directory"
        check = inspect_plugin_directory(target, manifest_only=bool(args.manifest_only))
        report = Report(errors=list(check.errors), warnings=list(check.warnings))
        report.errors.extend(check.manifest_check.errors)
        report.warnings.extend(check.manifest_check.warnings)
        report.ok = check.ok
        result["manifest"] = check.manifest_check.manifest
        result["files"] = check.names
        if not args.manifest_only:
            result["checks"] = "manifest+payload"
        else:
            result["checks"] = "manifest-only"
        result["valid"] = report.ok
        result["errors"] = report.errors
        result["warnings"] = report.warnings
        result["ok"] = report.ok
        return (EXIT_OK if report.ok else EXIT_FAILURE), result
    if target.suffix.lower() == SFPKG_SUFFIX:
        result["kind"] = "sfpkg-archive"
        check, errors, warnings = inspect_sfpkg(target)
        ok = check.ok and not errors
        result["manifest"] = check.manifest
        result["valid"] = ok
        result["errors"] = check.errors + errors
        result["warnings"] = check.warnings + warnings
        result["ok"] = ok
        result["checks"] = "manifest+payload"
        return (EXIT_OK if ok else EXIT_FAILURE), result
    if target.name.lower() != MANIFEST_LEAF:
        raise CliError(
            f"Unsupported validate target {target}: expected a plugin directory, a plugin.json, or a .sfpkg archive."
        )
    result["kind"] = "manifest"
    check = validate_manifest_file(target)
    result["manifest"] = check.manifest
    result["valid"] = check.ok
    result["errors"] = check.errors
    result["warnings"] = check.warnings
    result["ok"] = check.ok
    result["checks"] = "manifest-only"
    return (EXIT_OK if check.ok else EXIT_FAILURE), result


# ---------------------------------------------------------------------------
# Command: pack
# ---------------------------------------------------------------------------


def _sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _zip_info(name: str) -> zipfile.ZipInfo:
    info = zipfile.ZipInfo(name, date_time=ZIP_FIXED_DATE)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.create_system = 3  # Unix, stable across hosts
    info.external_attr = ZIP_FILE_MODE << 16
    info.internal_attr = 0
    info.flag_bits = 0
    return info


def build_sfpkg(payload: Mapping[str, bytes], destination: Path) -> str:
    """Write a deterministic ZIP.  Returns the archive SHA-256."""
    # Deterministic byte order, independent of filesystem enumeration order.
    names = sorted(payload, key=lambda n: n.encode("utf-8"))
    tmp = destination.with_name(destination.name + ".tmp")
    try:
        with open(tmp, "wb") as handle:
            with zipfile.ZipFile(handle, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
                for name in names:
                    zf.writestr(_zip_info(name), payload[name], compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp, destination)
    finally:
        try:
            if tmp.exists():
                tmp.unlink()
        except OSError:
            pass
    return _sha256_hex(destination.read_bytes())


def verify_written_sfpkg(path: Path, expected_names: Sequence[str]) -> list[str]:
    """Read the archive back and check structural integrity.  Returns problems."""
    problems: list[str] = []
    try:
        with zipfile.ZipFile(path, "r") as zf:
            names = [info.filename for info in zf.infolist()]
            if sorted(names) != sorted(expected_names):
                problems.append("Written archive entries do not match the payload.")
            for info in zf.infolist():
                if info.date_time != ZIP_FIXED_DATE:
                    problems.append(f"Non-deterministic timestamp for {info.filename!r}.")
                if info.compress_type != zipfile.ZIP_DEFLATED:
                    problems.append(f"Unexpected compression for {info.filename!r}.")
                if info.external_attr != (ZIP_FILE_MODE << 16):
                    problems.append(f"Non-deterministic attributes for {info.filename!r}.")
            bad = zf.testzip()
            if bad is not None:
                problems.append(f"CRC check failed for {bad!r}.")
    except (OSError, zipfile.BadZipFile) as exc:
        problems.append(f"Written archive is not readable: {exc}")
    return problems


def cmd_pack(args: argparse.Namespace) -> tuple[int, dict[str, Any]]:
    source = Path(args.plugin_dir)
    if not source.exists():
        raise CliError(f"Plugin directory does not exist: {source}")
    if not source.is_dir() or is_link(source):
        raise CliError("pack input must be a real plugin directory (not a file or symbolic link).")
    source = source.resolve()

    check = inspect_plugin_directory(source)
    if not check.ok:
        raise CliError(
            f"Refusing to pack {source}: the plugin directory does not pass validation.",
            details={"errors": check.manifest_check.errors + check.errors, "warnings": check.warnings},
        )
    if check.manifest_check.manifest is None:
        raise CliError(f"Refusing to pack {source}: plugin.json could not be validated.")
    manifest = check.manifest_check.manifest

    payload: dict[str, bytes] = {}
    for name in check.names:
        path = source / name
        if is_link(path):
            raise CliError(f"Refusing to pack symbolic link: {name!r}")
        try:
            payload[name] = path.read_bytes()
        except OSError as exc:
            raise CliError(f"Cannot read {name!r}: {exc}") from exc

    if args.out:
        destination = Path(args.out)
    else:
        destination = Path.cwd() / f"{manifest['id']}{SFPKG_SUFFIX}"
    if destination.suffix.lower() != SFPKG_SUFFIX:
        raise CliError(f"Package output must use the {SFPKG_SUFFIX} extension: {destination}")
    if destination.exists():
        if is_link(destination) or not destination.is_file():
            raise CliError(f"Refusing to overwrite a non-regular output path: {destination}")
    if is_within(destination, source):
        raise CliError("Refusing to write the package inside the input plugin directory.")
    destination.parent.mkdir(parents=True, exist_ok=True)

    archive_sha = build_sfpkg(payload, destination)
    problems = verify_written_sfpkg(destination, list(payload))
    if problems:
        raise CliError("The written package failed its own integrity check: " + "; ".join(problems))

    result = {
        "ok": True,
        "pluginId": manifest["id"],
        "entryAssembly": manifest["entryAssembly"],
        "archive": str(destination),
        "format": "sfpkg",
        "archiveSha256": archive_sha,
        "entries": [
            {"name": name, "size": len(payload[name]), "sha256": _sha256_hex(payload[name])}
            for name in sorted(payload, key=lambda n: n.encode("utf-8"))
        ],
        "warnings": check.warnings,
        "notes": [
            "A .sfpkg is a distribution-only artifact; the current host does not load it directly.",
            "Host install layout: extract the archive and place the entry DLL and plugin.json as siblings in one plugin directory.",
        ],
    }
    return EXIT_OK, result


# ---------------------------------------------------------------------------
# Command: new
# ---------------------------------------------------------------------------


@dataclass
class TemplateInfo:
    root: Path
    metadata: dict[str, Any]
    files: dict[str, bytes]  # template-relative posix path -> raw bytes


def _read_template_metadata(path: Path) -> dict[str, Any]:
    try:
        raw = path.read_bytes()
    except OSError as exc:
        raise CliError(f"Cannot read template metadata {path}: {exc}") from exc
    try:
        data = json.loads(raw.decode("utf-8-sig"), object_pairs_hook=_json_object_pairs_hook)
    except (UnicodeDecodeError, json.JSONDecodeError, ValueError) as exc:
        raise CliError(f"Invalid template.json ({path}): {exc}") from exc
    if not isinstance(data, dict):
        raise CliError(f"template.json must contain a JSON object: {path}")
    return data


def load_template(templates_root: Path, template_id: str) -> TemplateInfo:
    if not template_id or archive_name_problems(template_id) or "/" in template_id or "\\" in template_id:
        raise CliError(f"Invalid template id: {template_id!r}")
    root = templates_root / template_id
    if is_link(root) or not root.is_dir():
        raise CliError(f"Unknown template {template_id!r} under {templates_root}.")
    if not is_within(root, templates_root):
        raise CliError(f"Template {template_id!r} escapes the templates directory.")
    meta_path = root / "template.json"
    if is_link(meta_path) or not meta_path.is_file():
        raise CliError(f"Template {template_id!r} is missing template.json.")
    metadata = _read_template_metadata(meta_path)

    unknown = [key for key in metadata if key not in TEMPLATE_FIELDS]
    if unknown:
        raise CliError(f"template.json for {template_id!r} has unsupported field(s): {', '.join(unknown)}")
    missing = [key for key in TEMPLATE_REQUIRED if key not in metadata]
    if missing:
        raise CliError(f"template.json for {template_id!r} is missing field(s): {', '.join(missing)}")
    if metadata.get("schemaVersion") != 1 or isinstance(metadata.get("schemaVersion"), bool):
        raise CliError(f"template.json for {template_id!r} must declare schemaVersion 1.")
    if metadata.get("id") != template_id:
        raise CliError(f"template.json id {metadata.get('id')!r} does not match directory {template_id!r}.")
    status = metadata.get("status")
    if status not in TEMPLATE_STATUSES:
        raise CliError(f"template.json for {template_id!r} has invalid status {status!r}; expected ready or proposed.")
    for field_name in ("title", "description", "category", "prompt"):
        if not isinstance(metadata.get(field_name), str) or not metadata[field_name].strip():
            raise CliError(f"template.json for {template_id!r} requires non-empty string {field_name!r}.")
    if "notes" in metadata and not isinstance(metadata["notes"], str):
        raise CliError(f"template.json for {template_id!r} has a non-string 'notes'.")
    placeholders = metadata.get("placeholders")
    if not isinstance(placeholders, list) or not all(isinstance(item, str) for item in placeholders):
        raise CliError(f"template.json for {template_id!r} requires 'placeholders' to be an array of strings.")
    for token in placeholders:
        # The shared contract documents tokens as {{NAME}} or NAME; accept both.
        bare = token.strip()
        if bare.startswith("{{") and bare.endswith("}}"):
            bare = bare[2:-2]
        if bare not in SUPPORTED_PLACEHOLDERS:
            raise CliError(
                f"template.json for {template_id!r} documents unsupported placeholder {token!r}; "
                f"supported: {', '.join(SUPPORTED_PLACEHOLDERS)}."
            )

    files: dict[str, bytes] = {}
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        current = Path(dirpath)
        for dirname in list(dirnames):
            candidate = current / dirname
            if is_link(candidate):
                raise CliError(f"Symlinked template directory is not allowed: {candidate.relative_to(root).as_posix()}")
        for filename in filenames:
            candidate = current / filename
            rel = candidate.relative_to(root).as_posix()
            if rel == "template.json":
                continue
            if is_link(candidate):
                raise CliError(f"Symlinked template file is not allowed: {rel}")
            if not candidate.is_file():
                raise CliError(f"Template entry is not a regular file: {rel}")
            for problem in archive_name_problems(rel, flat=False):
                raise CliError(f"Unsafe template file path {rel!r}: {problem}")
            try:
                files[rel] = candidate.read_bytes()
            except OSError as exc:
                raise CliError(f"Cannot read template file {rel}: {exc}") from exc
    return TemplateInfo(root=root, metadata=metadata, files=files)


# C# reserved keywords (not contextual keywords), which cannot form the simple
# unescaped identifiers written into our source templates and manifest.
CSHARP_RESERVED_KEYWORDS = frozenset("""
abstract as base bool break byte case catch char checked class const continue
 decimal default delegate do double else enum event explicit extern false finally
 fixed float for foreach goto if implicit in int interface internal is lock long
 namespace new null object operator out override params private protected public
 readonly ref return sbyte sealed short sizeof stackalloc static string struct
 switch this throw true try typeof uint ulong unchecked unsafe ushort using
 virtual void volatile while
 __arglist __makeref __reftype __refvalue
""".split())


def derive_names(plugin_id: str) -> tuple[str, str, str]:
    """Derive ROOT_NAMESPACE and the SIMPLE {{ENTRY_TYPE}} class name.

    Shared template contract: ``{{ENTRY_TYPE}}`` is the simple C# class
    identifier and ``{{ROOT_NAMESPACE}}`` is the full namespace.  Templates
    write ``plugin.json`` ``entryType`` as ``{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}``
    and ``entryAssembly`` as ``{{ENTRY_TYPE}}.dll``.
    """
    parts = [part for part in re.split(r"[^0-9A-Za-z]+", plugin_id) if part]
    pascal_parts = [part[:1].upper() + part[1:] for part in parts]
    namespace_parts = ["_" + part if part[0].isdigit() else part for part in pascal_parts]
    namespace = ".".join(namespace_parts) if namespace_parts else "SLForgePlugin"
    entry_type = ("".join(pascal_parts) + "Plugin") if pascal_parts else "Plugin"
    if entry_type[0].isdigit():
        entry_type = "_" + entry_type
    return namespace, entry_type, namespace


def is_csharp_identifier(value: str) -> bool:
    return value not in CSHARP_RESERVED_KEYWORDS and bool(re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", value))


def is_csharp_namespace(value: str) -> bool:
    return bool(value) and all(is_csharp_identifier(part) for part in value.split("."))


def csharp_string_escape(value: str) -> str:
    """Escape a user-supplied value so it is safe inside a C# string literal.

    PLUGIN_NAME is used both in source (a name override string) and in README
    text, so the escaped form is substituted everywhere to keep generation
    deterministic and compilable.
    """
    out: list[str] = []
    for ch in value:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\r":
            out.append("\\r")
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\t":
            out.append("\\t")
        elif ch == "\0":
            out.append("\\0")
        elif ord(ch) < 32 or ord(ch) == 127:
            out.append(f"\\u{ord(ch):04x}")
        else:
            out.append(ch)
    return "".join(out)


def escape_sdk_project_xml(value: str) -> str:
    # SDK_PROJECT is a filesystem path. In a .csproj it occupies an XML
    # attribute; preserve the literal path after XML parsing.
    return xml_escape(value, {'"': "&quot;", "'": "&apos;"})


def render_template_text(
    rel: str,
    data: bytes,
    values: Mapping[str, str],
    *,
    template_id: str,
) -> bytes:
    """Substitute supported placeholders; binary files pass through unchanged."""
    if b"\x00" in data:
        if PLACEHOLDER_RE.search(data.decode("utf-8", errors="ignore")):
            raise CliError(f"Binary template file {rel} contains a placeholder; placeholders are text-only.")
        return data
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        if PLACEHOLDER_RE.search(data.decode("utf-8", errors="ignore")):
            raise CliError(f"Binary template file {rel} contains a placeholder; placeholders are text-only.")
        return data

    def replace(match: re.Match[str]) -> str:
        token = match.group(1)
        if token not in values:
            raise CliError(
                f"Template {template_id!r} file {rel} uses unsupported placeholder {{{{{token}}}}}; "
                f"supported: {', '.join(SUPPORTED_PLACEHOLDERS)}."
            )
        if token == "SDK_PROJECT" and rel.lower().endswith(".csproj"):
            return escape_sdk_project_xml(values[token])
        return values[token]

    return PLACEHOLDER_RE.sub(replace, text).encode("utf-8")


def render_template(meta: Mapping[str, Any], files: Mapping[str, bytes], values: Mapping[str, str], template_id: str) -> dict[str, bytes]:
    rendered: dict[str, bytes] = {}
    for rel in sorted(files, key=lambda n: n.encode("utf-8")):
        rendered[rel] = render_template_text(rel, files[rel], values, template_id=template_id)
    return rendered


def reject_scaffold_links(path: Path) -> None:
    """Check the lexical path before resolving it, including broken links."""
    for component in (*reversed(path.parents), path):
        try:
            info = component.lstat()
        except FileNotFoundError:
            continue
        except OSError as exc:
            raise CliError(f"Cannot inspect scaffold output path {component}: {exc}") from exc
        # Windows directory junctions also redirect writes through a path.
        reparse_tag = getattr(info, "st_reparse_tag", 0)
        if stat.S_ISLNK(info.st_mode) or reparse_tag == getattr(stat, "IO_REPARSE_TAG_MOUNT_POINT", -1):
            raise CliError(f"Refusing to write through a symbolic link or junction: {component}")


def validate_scaffold_target(target: Path, out: Path, rel: str) -> None:
    reject_scaffold_links(target)
    if not is_within(target, out):
        raise CliError(f"Refusing to write outside the output directory: {rel}")
    try:
        info = target.lstat()
    except FileNotFoundError:
        return
    except OSError as exc:
        raise CliError(f"Cannot inspect scaffold output file {rel}: {exc}") from exc
    if not stat.S_ISREG(info.st_mode):
        raise CliError(f"Refusing to overwrite a non-regular path: {rel}")
    if info.st_nlink > 1:
        raise CliError(f"Refusing to overwrite a hardlinked path: {rel}")


def cmd_new(args: argparse.Namespace) -> tuple[int, dict[str, Any]]:
    plugin_id = args.plugin_id or args.id
    if args.plugin_id and args.id and args.plugin_id != args.id:
        raise CliError("Conflicting plugin ids supplied via the positional argument and --id.")
    if not plugin_id:
        raise CliError("A plugin id is required: slforge new <plugin-id> --template <template-id>")
    if not is_valid_plugin_id(plugin_id):
        raise CliError(
            "Invalid plugin id: must be <=128 UTF-8 bytes with no whitespace/control, '/' or '\\', and not '.' or '..'."
        )
    if not args.template:
        raise CliError("--template <template-id> is required.")

    templates_root = Path(args.templates_root) if args.templates_root else default_templates_root()
    template = load_template(templates_root, args.template)
    metadata = template.metadata
    status = metadata["status"]
    if status == "proposed" and not args.allow_proposed:
        raise CliError(
            f"Template {args.template!r} is PROPOSED and gated. Re-run with --allow-proposed to generate it; "
            "proposed templates may reference extension points that do not exist yet."
        )

    sdk_is_assembly = False
    if args.sdk:
        sdk = Path(args.sdk).expanduser()
        if not sdk.is_absolute():
            sdk = Path.cwd() / sdk
        sdk = sdk.resolve()
        if not sdk.is_file():
            raise CliError(f"--sdk does not name an existing project or SDK assembly: {sdk}")
        sdk_is_assembly = sdk.suffix.lower() == ".dll"
        if sdk.suffix.lower() not in (".csproj", ".dll"):
            raise CliError(f"--sdk must name a .csproj project or an exported SLForge.SDK.dll: {sdk}")
    else:
        sdk = default_sdk_project()
        if not sdk.is_file():
            raise CliError(
                "Cannot resolve the repository SDK project (slforge/SLForge.SDK/SLForge.SDK.csproj). "
                "Pass --sdk <path-to-csproj> so the generated project is not left non-compiling."
            )
        sdk = sdk.resolve()

    if args.out:
        out = Path(args.out).expanduser()
    else:
        if any(ch in plugin_id for ch in '<>:"|?*') or plugin_id in (".", ".."):
            raise CliError("The plugin id is not usable as a directory name; pass --out <directory>.")
        out = Path.cwd() / plugin_id
    if not out.is_absolute():
        out = Path.cwd() / out
    if not out.is_absolute():
        raise CliError("Output path must be absolute or relative to the current directory.")
    reject_scaffold_links(out)
    out = out.resolve()
    if out.exists():
        if not out.is_dir():
            raise CliError(f"Output path exists and is not a directory: {out}")
        if any(out.iterdir()) and not args.force:
            raise CliError(f"Output directory is not empty: {out}. Pass --force to overwrite template files.")

    try:
        sdk_relative = os.path.relpath(sdk, out).replace(os.sep, "/")
    except ValueError:
        # Different drive/volume (e.g. project on C:, checkout on D:): use an
        # absolute forward-slash path rather than silently producing a bad path.
        sdk_relative = sdk.as_posix()
    # XML attribute escaping is not MSBuild escaping. Refuse ambiguous
    # literal reference paths rather than emit something that MSBuild may
    # expand, percent-decode, glob or split into multiple project items.
    if any(ch in sdk_relative for ch in ";%$*?") or "@(" in sdk_relative:
        raise CliError(
            "The SDK reference path contains unsupported MSBuild item/expression or escape syntax. "
            "Choose an SDK path without ';', '%', '$', '*', '?' or '@('."
        )
    namespace, entry_type, _ = derive_names(plugin_id)
    if args.namespace and not is_csharp_namespace(args.namespace):
        raise CliError("--namespace must be a dot-separated C# namespace of valid identifiers.")
    if args.entry_type and not is_csharp_identifier(args.entry_type):
        raise CliError("--entry-type must be a simple C# class identifier (the template writes ROOT_NAMESPACE.ENTRY_TYPE).")
    name = args.name if args.name is not None else plugin_id
    if not name.strip():
        raise CliError("--name must not be empty or whitespace.")
    values = {
        "PLUGIN_ID": plugin_id,
        # Escaped because templates embed PLUGIN_NAME in C# string literals.
        "PLUGIN_NAME": csharp_string_escape(name),
        "ROOT_NAMESPACE": args.namespace or namespace,
        "ENTRY_TYPE": args.entry_type or entry_type,
        "SDK_PROJECT": sdk_relative,
    }
    rendered = render_template(metadata, template.files, values, args.template)

    if sdk_is_assembly:
        # An exported SDK is a set of assemblies, not a project. Replace the
        # template's ProjectReference with an explicit SDK DLL reference so
        # plugins can be built from the extracted SDK archive.
        project_reference = f'<ProjectReference Include="{escape_sdk_project_xml(sdk_relative)}" />'.encode("utf-8")
        assembly_reference = (
            '<Reference Include="SLForge.SDK">\n'
            f'      <HintPath>{xml_escape(sdk_relative)}</HintPath>\n'
            '      <Private>false</Private>\n'
            '    </Reference>'
        ).encode("utf-8")
        replaced = False
        for rendered_name, content in list(rendered.items()):
            if rendered_name.endswith(".csproj") and project_reference in content:
                rendered[rendered_name] = content.replace(project_reference, assembly_reference)
                replaced = True
        if not replaced:
            raise CliError(
                "--sdk naming an exported .dll requires a template whose .csproj contains "
                "the {{SDK_PROJECT}} reference."
            )

    warnings: list[str] = []
    if "plugin.json" not in rendered:
        warnings.append("The template did not render a plugin.json; validate/pack will fail until one is added.")
    else:
        manifest_check = validate_manifest_bytes(rendered["plugin.json"])
        if not manifest_check.ok:
            raise CliError(
                "The rendered plugin.json does not satisfy the API 2 manifest contract; refusing to write.",
                details={"errors": manifest_check.errors},
            )
        if not manifest_check.manifest or manifest_check.manifest["entryAssembly"] not in rendered:
            warnings.append(
                "The rendered plugin.json names an entryAssembly that is not generated by this template; "
                "build it before validate/pack."
            )
        warnings.extend(manifest_check.warnings)
    if status == "proposed":
        combined = b"\n".join(rendered.values())
        if b"PROPOSED" not in combined:
            warnings.append("Template is marked proposed but generated files do not visibly contain 'PROPOSED'.")

    # Write only after every check has passed, and only beneath the output root.
    ordered = sorted(rendered, key=lambda n: n.encode("utf-8"))
    for rel in ordered:
        validate_scaffold_target(out / rel, out, rel)
    written: list[str] = []
    for rel in ordered:
        target = out / rel
        validate_scaffold_target(target, out, rel)
        try:
            target.parent.mkdir(parents=True, exist_ok=True)
            with open(target, "wb") as handle:
                handle.write(rendered[rel])
        except OSError as exc:
            raise CliError(f"Cannot write {rel}: {exc}") from exc
        written.append(rel)

    result = {
        "ok": True,
        "pluginId": plugin_id,
        "name": name,
        "templateId": args.template,
        "templateStatus": status,
        "output": str(out),
        "files": written,
        "values": values,
        "sdkProject": sdk_relative,
        "warnings": warnings,
        "notes": (
            ["This template is PROPOSED; its extension point may not exist in the current runtime."]
            if status == "proposed"
            else []
        ),
    }
    return EXIT_OK, result


# ---------------------------------------------------------------------------
# Command: build
# ---------------------------------------------------------------------------


def _find_project_file(directory: Path) -> Path | None:
    candidates = sorted(p for p in directory.iterdir() if p.is_file() and p.suffix.lower() == ".csproj")
    if not candidates:
        return None
    non_test = [p for p in candidates if "test" not in p.stem.lower()]
    return (non_test or candidates)[0]


def cmd_build(args: argparse.Namespace) -> tuple[int, dict[str, Any]]:
    project = Path(args.project or ".").expanduser()
    if project.is_file():
        csproj = project
        project_dir = project.parent
    else:
        project_dir = project.resolve()
        if not project_dir.is_dir():
            raise CliError(f"Project directory does not exist: {project}")
        if args.project_file:
            csproj = Path(args.project_file)
            if not csproj.is_absolute():
                csproj = project_dir / csproj
            csproj = csproj.resolve()
        else:
            csproj = _find_project_file(project_dir)
            if csproj is None:
                raise CliError(f"No .csproj found in {project_dir}; pass --project-file or run from a plugin project.")
    if is_link(csproj) or not csproj.is_file():
        raise CliError(f"Project file does not exist or is not a regular file: {csproj}")
    if csproj.suffix.lower() != ".csproj":
        raise CliError(f"Build project must be a .csproj file: {csproj}")
    if not is_within(csproj, project_dir):
        raise CliError("The project file must be inside the selected project directory.")

    dotnet = shutil.which("dotnet")
    availability = {
        "dotnet": {"available": dotnet is not None, "path": dotnet},
        "required": "A .NET SDK providing 'dotnet' is required to compile managed plugins.",
    }
    command = [dotnet or "dotnet", "build", str(csproj), "-c", args.configuration, "--nologo"]
    result: dict[str, Any] = {
        "ok": True,
        "project": str(project_dir),
        "projectFile": str(csproj),
        "configuration": args.configuration,
        "dryRun": bool(args.dry_run),
        "dotnet": availability["dotnet"],
        "command": command,
        "executed": False,
        "exitCode": None,
        "notes": [
            "build only wraps the .NET SDK; it does not load plugin assemblies.",
            "A .sfpkg is not produced by build; use 'pack' on the built plugin directory.",
        ],
    }

    if args.dry_run:
        for flag_name, flag_value in (("sdk", args.sdk), ("skip-restore", args.skip_restore)):
            if flag_value:
                result["notes"].append(f"--{flag_name} was accepted but is ignored by --dry-run.")
        if dotnet is None:
            result["dotnet"]["message"] = "dotnet was not found on PATH; no build was run."
            result["ok"] = True
            result["warnings"] = ["dotnet is unavailable; a real build would fail until the .NET SDK is installed."]
            return EXIT_UNAVAILABLE, result
        result["warnings"] = []
        return EXIT_OK, result

    if dotnet is None:
        result["ok"] = False
        result["error"] = "dotnet was not found on PATH; install the .NET SDK to build managed plugins."
        result["warnings"] = ["Build not executed: prerequisite 'dotnet' is unavailable."]
        return EXIT_UNAVAILABLE, result

    if args.skip_restore:
        command.append("--no-restore")
    result["command"] = command
    result["notes"].append("Actual build execution uses the local .NET SDK and is outside the Python test window.")
    try:
        completed = subprocess.run(
            command,
            cwd=str(project_dir),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except OSError as exc:
        result["ok"] = False
        result["error"] = f"Failed to invoke dotnet: {exc}"
        return EXIT_UNAVAILABLE, result
    result["executed"] = True
    result["exitCode"] = completed.returncode
    result["stdout"] = completed.stdout
    result["stderr"] = completed.stderr
    if completed.returncode != 0:
        result["ok"] = False
        result["error"] = f"dotnet build failed with exit code {completed.returncode}."
        return EXIT_FAILURE, result
    return EXIT_OK, result


# ---------------------------------------------------------------------------
# Command: doctor
# ---------------------------------------------------------------------------


def cmd_doctor(args: argparse.Namespace) -> tuple[int, dict[str, Any]]:
    checks: list[dict[str, str]] = []
    templates_root = Path(args.templates_root) if args.templates_root else default_templates_root()
    sdk = default_sdk_project()

    def add(check_id: str, status: str, detail: str) -> None:
        checks.append({"id": check_id, "status": status, "detail": detail})

    py_ok = sys.version_info >= (3, 9)
    add("python", "ok" if py_ok else "error", f"Python {sys.version.split()[0]} (requires >= 3.9).")
    add("cli", "ok", f"slforge {CLI_VERSION} at {Path(__file__).resolve()}.")
    root = repo_root()
    add("repository", "ok" if root.is_dir() else "warn", f"Repository root: {root}.")
    add("stdlib-only", "ok", "No third-party Python dependencies are imported.")

    template_count = 0
    ready = 0
    proposed = 0
    if templates_root.is_dir():
        for child in sorted(templates_root.iterdir()):
            if child.is_dir() and (child / "template.json").is_file():
                template_count += 1
                try:
                    meta = _read_template_metadata(child / "template.json")
                    status = meta.get("status")
                    if status == "ready":
                        ready += 1
                    elif status == "proposed":
                        proposed += 1
                except CliError:
                    pass
        add(
            "templates",
            "ok" if template_count else "warn",
            f"{template_count} template(s) under {templates_root} (ready={ready}, proposed={proposed}).",
        )
    else:
        add("templates", "warn", f"Template root not found: {templates_root}.")

    add("sdk", "ok" if sdk.is_file() else "warn", f"SDK project: {sdk} (present={sdk.is_file()}).")
    dotnet = shutil.which("dotnet")
    add("dotnet", "ok" if dotnet else "warn", f"dotnet: {dotnet}" if dotnet else "dotnet not found on PATH; 'build' is unavailable.")
    add("manifest-api", "ok", f"Managed plugin.json API version: {MANIFEST_API_VERSION}.")
    add("archive-format", "ok", ".sfpkg is a deterministic ZIP distribution artifact only.")
    add("rust-plugins", "ok", "Rust plugins are statically linked; no dynamic Rust packaging is offered.")
    add("assembly-loading", "ok", "This CLI never loads or executes plugin assemblies.")

    errors = [c for c in checks if c["status"] == "error"]
    warnings = [c["detail"] for c in checks if c["status"] == "warn"]
    result = {
        "ok": not errors,
        "checks": checks,
        "errors": errors,
        "warnings": warnings,
        "write": "read-only",
    }
    return (EXIT_FAILURE if errors else EXIT_OK), result


# ---------------------------------------------------------------------------
# Command: info
# ---------------------------------------------------------------------------


def cmd_info(args: argparse.Namespace) -> tuple[int, dict[str, Any]]:
    templates_root = Path(args.templates_root) if args.templates_root else default_templates_root()
    sdk = default_sdk_project()
    templates: list[dict[str, str]] = []
    if templates_root.is_dir():
        for child in sorted(templates_root.iterdir()):
            meta_path = child / "template.json"
            if child.is_dir() and meta_path.is_file():
                try:
                    meta = _read_template_metadata(meta_path)
                    templates.append(
                        {
                            "id": str(meta.get("id", child.name)),
                            "status": str(meta.get("status", "unknown")),
                            "title": str(meta.get("title", "")),
                        }
                    )
                except CliError:
                    templates.append({"id": child.name, "status": "invalid", "title": ""})
    result = {
        "ok": True,
        "name": CLI_NAME,
        "version": CLI_VERSION,
        "python": sys.version.split()[0],
        "commands": ["new", "build", "pack", "validate", "doctor", "info"],
        "manifest": {
            "file": MANIFEST_LEAF,
            "apiVersion": MANIFEST_API_VERSION,
            "fields": list(MANIFEST_FIELDS),
            "requiredFields": list(MANIFEST_REQUIRED),
            "source": SOURCES["manifest"],
        },
        "placeholders": list(SUPPORTED_PLACEHOLDERS),
        "templatesRoot": str(templates_root),
        "templates": templates,
        "sdkProject": str(sdk),
        "packaging": {
            "archive": SFPKG_SUFFIX,
            "kind": "deterministic ZIP",
            "distributionOnly": True,
            "hostInstallLayout": "extracted entry DLL and plugin.json as direct siblings in a plugin directory",
            "hostLoadsSfpkgDirectly": False,
        },
        "rustPlugins": "statically linked; not dynamically packaged and not described by plugin.json",
        "assemblyLoading": "never loads or executes plugin assemblies",
    }
    return EXIT_OK, result


# ---------------------------------------------------------------------------
# Output and argument parsing
# ---------------------------------------------------------------------------


def _print_human(command: str, data: dict[str, Any], ok: bool) -> None:
    def line(text: str = "") -> None:
        print(text)

    if command == "validate":
        line(f"target: {data.get('target')} ({data.get('kind')})")
        if data.get("manifest"):
            m = data["manifest"]
            line(f"plugin: {m.get('id')}  apiVersion: {m.get('apiVersion')}")
            line(f"entryAssembly: {m.get('entryAssembly')}")
            line(f"entryType: {m.get('entryType')}")
            line(f"dependencies: {', '.join(m.get('dependencies') or []) or '(none)'}")
            line(f"sharedAssemblies: {', '.join(m.get('sharedAssemblies') or []) or '(none)'}")
        line(f"result: {'VALID' if ok else 'INVALID'} ({data.get('checks')})")
        for err in data.get("errors", []):
            line(f"error [{err.get('code')}]: {err.get('message')}")
        for warning in data.get("warnings", []):
            line(f"warning: {warning}")
        return
    if command == "pack":
        line(f"packed plugin {data.get('pluginId')} -> {data.get('archive')}")
        line(f"sha256: {data.get('archiveSha256')}")
        for entry in data.get("entries", []):
            line(f"  {entry['name']}  {entry['size']} bytes")
        for warning in data.get("warnings", []):
            line(f"warning: {warning}")
        for note in data.get("notes", []):
            line(f"note: {note}")
        return
    if command == "new":
        line(f"created plugin {data.get('pluginId')} from template {data.get('templateId')} ({data.get('templateStatus')})")
        line(f"output: {data.get('output')}")
        line(f"sdk: {data.get('sdkProject')}")
        for name in data.get("files", []):
            line(f"  {name}")
        for warning in data.get("warnings", []):
            line(f"warning: {warning}")
        for note in data.get("notes", []):
            line(f"note: {note}")
        return
    if command == "build":
        line(f"project: {data.get('projectFile')}")
        line(f"dotnet: {'available at ' + str(data['dotnet'].get('path')) if data.get('dotnet', {}).get('available') else 'NOT FOUND'}")
        line(f"mode: {'dry-run (nothing executed)' if data.get('dryRun') else ('executed' if data.get('executed') else 'not executed')}")
        line("command: " + " ".join(str(part) for part in data.get("command", [])))
        if data.get("error"):
            line(f"error: {data['error']}")
        for warning in data.get("warnings", []):
            line(f"warning: {warning}")
        for note in data.get("notes", []):
            line(f"note: {note}")
        return
    if command == "doctor":
        for item in data.get("checks", []):
            line(f"[{item['status'].upper()}] {item['id']}: {item['detail']}")
        line(f"result: {'OK' if ok else 'PROBLEMS FOUND'} (read-only)")
        return
    if command == "info":
        line(f"{data.get('name')} {data.get('version')} (Python {data.get('python')})")
        line("commands: " + ", ".join(data.get("commands", [])))
        line(f"manifest: {MANIFEST_LEAF} API {data.get('manifest', {}).get('apiVersion')} fields: " + ", ".join(data.get("manifest", {}).get("fields", [])))
        line(f"templates: {len(data.get('templates', []))} found under {data.get('templatesRoot')}")
        for template in data.get("templates", []):
            line(f"  {template['id']} [{template['status']}] {template['title']}")
        line(f"packaging: deterministic {SFPKG_SUFFIX} ZIP; distribution only; host install layout is extracted DLL + plugin.json siblings")
        line("rust plugins: statically linked; no dynamic packaging")
        line("assemblies are never loaded by this CLI")
        return
    line(json.dumps(data, indent=2, ensure_ascii=False))


def _add_json(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--json", action="store_true", help="Emit machine-readable JSON.")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="slforge",
        description="SLForge developer CLI: scaffold, build, validate and pack managed plugins (API 2).",
    )
    parser.add_argument("--version", action="version", version=f"slforge {CLI_VERSION}")
    parser.add_argument("--json", action="store_true", dest="json_global", help="Emit machine-readable JSON.")
    sub = parser.add_subparsers(dest="command", required=True)

    p_new = sub.add_parser("new", help="Create a plugin from a repository template.")
    p_new.add_argument("plugin_id", nargs="?", help="Plugin id (e.g. example.hello).")
    p_new.add_argument("--id", help="Plugin id (alternative to the positional form).")
    p_new.add_argument("--template", required=True, help="Template id under templates/plugins/.")
    p_new.add_argument("--name", help="PLUGIN_NAME placeholder value (default: the plugin id).")
    p_new.add_argument("--namespace", help="ROOT_NAMESPACE placeholder value.")
    p_new.add_argument("--entry-type", dest="entry_type", help="ENTRY_TYPE placeholder value.")
    p_new.add_argument(
        "--sdk",
        help="Path to the SLForge.SDK .csproj, or to an exported SLForge.SDK.dll (uses a HintPath reference).",
    )
    p_new.add_argument("--out", help="Output directory (default: ./<plugin-id>).")
    p_new.add_argument("--templates-root", dest="templates_root", help="Override the templates/plugins root.")
    p_new.add_argument("--allow-proposed", action="store_true", help="Allow generating a PROPOSED template.")
    p_new.add_argument("--force", action="store_true", help="Overwrite template files in a non-empty output directory.")
    _add_json(p_new)
    p_new.set_defaults(handler=cmd_new)

    p_build = sub.add_parser("build", help="Build a plugin project through the .NET SDK.")
    p_build.add_argument("--project", help="Project directory (default: current directory) or a .csproj path.")
    p_build.add_argument("--project-file", dest="project_file", help="Explicit .csproj inside the project directory.")
    p_build.add_argument("--configuration", choices=["Debug", "Release"], default="Debug")
    p_build.add_argument("--sdk", help="Reserved for symmetry with new; the SDK is resolved by the project.")
    p_build.add_argument("--skip-restore", action="store_true", help="Pass --no-restore to dotnet build.")
    p_build.add_argument("--dry-run", action="store_true", help="Report the planned build and prerequisites without executing dotnet.")
    _add_json(p_build)
    p_build.set_defaults(handler=cmd_build)

    p_pack = sub.add_parser("pack", help="Create a deterministic .sfpkg from an already-built plugin directory.")
    p_pack.add_argument("plugin_dir", help="Directory containing plugin.json and the built entry DLL.")
    p_pack.add_argument("--out", "-o", help="Output .sfpkg path (default: ./<plugin-id>.sfpkg).")
    _add_json(p_pack)
    p_pack.set_defaults(handler=cmd_pack)

    p_validate = sub.add_parser("validate", help="Validate a plugin directory, plugin.json or .sfpkg (read-only).")
    p_validate.add_argument("target", help="Plugin directory, plugin.json or .sfpkg archive.")
    p_validate.add_argument("--manifest-only", action="store_true", help="Validate the manifest without checking entry payload presence.")
    _add_json(p_validate)
    p_validate.set_defaults(handler=cmd_validate)

    p_doctor = sub.add_parser("doctor", help="Report toolchain and environment availability (read-only).")
    p_doctor.add_argument("--templates-root", dest="templates_root", help="Override the templates/plugins root.")
    _add_json(p_doctor)
    p_doctor.set_defaults(handler=cmd_doctor)

    p_info = sub.add_parser("info", help="Describe CLI capabilities and the plugin contract.")
    p_info.add_argument("--templates-root", dest="templates_root", help="Override the templates/plugins root.")
    _add_json(p_info)
    p_info.set_defaults(handler=cmd_info)
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    want_json = bool(getattr(args, "json", False) or getattr(args, "json_global", False))
    command = args.command
    handler = args.handler
    try:
        code, data = handler(args)
    except CliError as exc:
        data = {"ok": False, "command": command, "error": {"code": "COMMAND_FAILED", "message": exc.message}}
        if exc.details is not None:
            data["details"] = exc.details
        if want_json:
            print(json.dumps(data, indent=2, ensure_ascii=False, sort_keys=False))
        else:
            print(f"error: {exc.message}")
            if isinstance(exc.details, dict):
                for err in exc.details.get("errors", []):
                    if isinstance(err, dict):
                        print(f"error [{err.get('code')}]: {err.get('message')}")
                    else:
                        print(f"error: {err}")
                for warning in exc.details.get("warnings", []):
                    print(f"warning: {warning}")
        return exc.code
    if want_json:
        print(json.dumps(data, indent=2, ensure_ascii=False, sort_keys=False))
    else:
        _print_human(command, data, bool(data.get("ok")))
    return code


if __name__ == "__main__":
    sys.exit(main())
