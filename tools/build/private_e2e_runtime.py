"""Observe only the native modules of the owned private-runtime E2E child."""

from __future__ import annotations

import json
import os
import re
import stat
import subprocess
import sys
import tomllib
from pathlib import Path, PurePosixPath


def module_names(rid: str) -> tuple[str, str, str]:
    if rid == "win-x64":
        return "hostfxr.dll", "hostpolicy.dll", "coreclr.dll"
    if rid == "linux-x64":
        return "libhostfxr.so", "libhostpolicy.so", "libcoreclr.so"
    raise ValueError(f"unsupported runtime RID: {rid}")


def windows_drive_path(value: str | Path) -> Path:
    """Normalize only the Win32 extended-length *local drive* spelling."""
    text = str(value)
    if text.startswith("\\\\?\\"):
        text = text[4:]
    # No UNC, device namespace, relative paths, alternate streams, or other aliases.
    if not re.fullmatch(r"[A-Za-z]:\\(?:[^\\/:]+\\)*[^\\/:]+", text):
        raise ValueError("runtime module is not an absolute Windows local-drive path")
    components = text[3:].split("\\")
    if any(part in (".", "..") for part in components) or text.endswith(" (deleted)") or "\x00" in text:
        raise ValueError("runtime module path contains an unsupported alias")
    return Path(text)


def expected_modules(install: Path, rid: str) -> dict[str, Path] | None:
    """Require the copied private kit's explicit relocatable configuration and inventory."""
    settings = tomllib.loads((install / "slrusted.toml").read_text(encoding="utf-8")).get("slforge", {})
    app_config = install / "AppData" / "SLForge" / "slforge.toml"
    app = tomllib.loads(app_config.read_text(encoding="utf-8")) if app_config.is_file() else {}
    receipt_path = install / "release-manifest.json"
    server = json.loads(receipt_path.read_text(encoding="utf-8")).get("slforge", {}) if receipt_path.is_file() else {}
    root = install / "slforge" / "dotnet"
    manifest_path = install / "slforge" / "dotnet-manifest.json"
    if ("dotnet_root" not in settings and "dotnet_root" not in app
            and "private_dotnet" not in server
            and not root.exists() and not root.is_symlink()
            and not manifest_path.exists() and not manifest_path.is_symlink()):
        return None  # The existing installed-runtime FDD scenario.
    if settings.get("dotnet_root") != "slforge/dotnet" or not isinstance(server.get("private_dotnet"), dict):
        raise SystemExit("FAIL: private E2E requires the shipped explicit relative dotnet_root and server receipt")

    # Reuse the packaging verifier rather than duplicating its archive identity rules.
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "release"))
    import private_runtime
    summary = server["private_dotnet"]
    private_runtime.verify_runtime(install, summary, rid, server["runtime"]["required_runtime"]["version"])
    if rid == "linux-x64":
        manifest, _ = private_runtime.load_json(manifest_path)
        for relative, row in private_runtime.verified_rows(manifest, rid).items():
            if stat.S_IMODE((root / relative).stat().st_mode) != row["mode"]:
                raise SystemExit(f"FAIL: copied private runtime mode differs: {relative}")
    version = summary["version"]
    fxr, policy, clr = module_names(rid)
    framework = root / "shared" / "Microsoft.NETCore.App" / version
    files = {fxr: root / "host" / "fxr" / version / fxr,
             policy: framework / policy, clr: framework / clr}
    resolved = {name: path.resolve(strict=True) for name, path in files.items()}
    if rid == "win-x64" and os.name == "nt":
        # The verified copied runtime root and its exact module files must remain
        # inside that installation, not merely resolve to a file of the same name.
        exact_root = windows_drive_path(root)
        if (windows_drive_path(root.resolve(strict=True)) != exact_root
                or not exact_root.is_relative_to(windows_drive_path(install.resolve(strict=True)))):
            raise SystemExit("FAIL: copied private runtime root has an unexpected canonical path")
        for name, path in resolved.items():
            canonical = windows_drive_path(path)
            if canonical != windows_drive_path(files[name]) or not canonical.is_relative_to(exact_root):
                raise SystemExit(f"FAIL: copied private runtime module has an unexpected canonical path: {name}")
            resolved[name] = canonical
    return resolved


def linux_module_paths(text: str, names: tuple[str, ...]) -> dict[str, set[str]]:
    """One runtime library can have multiple mapped segments."""
    result = {name: set() for name in names}
    for line in text.splitlines():
        fields = line.split(maxsplit=5)
        if len(fields) != 6:
            continue
        path = fields[5]
        name = PurePosixPath(path.removesuffix(" (deleted)")).name
        if name not in result:
            continue
        if path.endswith(" (deleted)") or not PurePosixPath(path).is_absolute():
            raise OSError(f"invalid mapped runtime library: {name}")
        result[name].add(path)
    return result


def windows_module_paths(pid: int, names: tuple[str, ...]) -> dict[str, set[str]]:
    """Read the module list of the Popen-owned child, with only query/read rights."""
    import ctypes
    from ctypes import wintypes

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.CloseHandle.restype = wintypes.BOOL
    psapi.EnumProcessModulesEx.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.HMODULE),
                                          wintypes.DWORD, ctypes.POINTER(wintypes.DWORD), wintypes.DWORD]
    psapi.EnumProcessModulesEx.restype = wintypes.BOOL
    psapi.GetModuleFileNameExW.argtypes = [wintypes.HANDLE, wintypes.HMODULE,
                                          wintypes.LPWSTR, wintypes.DWORD]
    psapi.GetModuleFileNameExW.restype = wintypes.DWORD

    # PROCESS_QUERY_INFORMATION | PROCESS_VM_READ; never write/control the process.
    handle = kernel.OpenProcess(0x0400 | 0x0010, False, pid)
    if not handle:
        raise ctypes.WinError(ctypes.get_last_error())
    result = {name: set() for name in names}
    try:
        # LIST_MODULES_ALL; only this child's PID, no system-wide enumeration.
        for capacity in (256, 4096):
            modules = (wintypes.HMODULE * capacity)()
            needed = wintypes.DWORD()
            if not psapi.EnumProcessModulesEx(handle, modules, ctypes.sizeof(modules), ctypes.byref(needed), 3):
                raise ctypes.WinError(ctypes.get_last_error())
            if needed.value <= ctypes.sizeof(modules):
                break
        else:
            raise OSError("owned child module list exceeds the bounded snapshot capacity")
        if needed.value == 0 or needed.value % ctypes.sizeof(wintypes.HMODULE):
            raise OSError("owned child module snapshot returned an invalid size")
        for module in modules[:needed.value // ctypes.sizeof(wintypes.HMODULE)]:
            buffer = ctypes.create_unicode_buffer(32768)
            length = psapi.GetModuleFileNameExW(handle, module, buffer, len(buffer))
            if not length or length >= len(buffer) - 1:
                if not length:
                    raise ctypes.WinError(ctypes.get_last_error())
                raise OSError("owned child module path exceeded the snapshot buffer")
            path = buffer.value
            name = Path(path).name.casefold()
            if name in result:
                result[name].add(path)
    finally:
        kernel.CloseHandle(handle)
    return result


def observe_modules(process: subprocess.Popen, rid: str) -> dict[str, list[str]]:
    """No process is created or modified; refuse a snapshot of an exited child."""
    if process.poll() is not None:
        raise OSError("owned server exited before runtime module snapshot")
    names = module_names(rid)
    if rid == "win-x64" and os.name == "nt":
        raw = windows_module_paths(process.pid, names)
    elif rid == "linux-x64" and sys.platform.startswith("linux"):
        try:
            text = Path(f"/proc/{process.pid}/maps").read_text(encoding="utf-8")
        except UnicodeError as error:
            raise OSError("owned child module snapshot has invalid path encoding") from error
        raw = linux_module_paths(text, names)
    else:
        raise OSError("cannot inspect runtime modules for this native RID")
    if process.poll() is not None:
        raise OSError("owned server exited during runtime module snapshot")
    if rid == "win-x64":
        # Preserve the PSAPI spelling until the exact path/identity comparison.
        # Resolving it here would hide an unrelated path alias.
        return {name: sorted(paths) for name, paths in raw.items()}
    return {name: sorted({str(Path(path).resolve(strict=True)) for path in paths})
            for name, paths in raw.items()}


def matches_private_paths(actual: dict[str, list[str]], expected: dict[str, Path]) -> bool:
    if actual.keys() != expected.keys() or any(len(actual[name]) != 1 for name in expected):
        return False
    if os.name != "nt":
        return all(Path(actual[name][0]) == path for name, path in expected.items())
    try:
        for name, path in expected.items():
            observed = windows_drive_path(actual[name][0])
            pinned = windows_drive_path(path)
            if observed != pinned:
                return False
            # The spelling and exact canonical file identity must both agree.
            # A different hardlink/symlink, missing file or device path is not a match.
            observed_final = windows_drive_path(observed.resolve(strict=True))
            pinned_final = windows_drive_path(pinned.resolve(strict=True))
            if (observed_final != observed or pinned_final != pinned
                    or observed_final != pinned_final or not observed_final.is_file()
                    or not observed_final.samefile(pinned_final)):
                return False
        return True
    except (OSError, ValueError, RuntimeError):
        return False


def missing_root_passed(result: dict, rid: str) -> bool:
    message = result.get("startup_error")
    modules = result.get("modules")
    return (result.get("missing_root") is True
            and result.get("startup_state") == "disabled"
            and isinstance(message, str) and message.startswith("SLForge disabled: private .NET root unavailable:")
            and isinstance(modules, dict) and modules.keys() == set(module_names(rid))
            and all(value == [] for value in modules.values())
            and "module_error" in result and result["module_error"] is None
            and "command_error" in result and result["command_error"] is None
            and result.get("greenfield_started") is False
            and result.get("quit_sent") is True and result.get("exit_code") == 0
            and result.get("forced_kill") is False)
