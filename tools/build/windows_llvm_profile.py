"""Opt-in, process-local Windows x64 LLVM/MSVC-ABI build profile.

No tool installation, download, subprocess launch, ambient tool discovery,
or modification of default build settings. The caller must execute the
returned Known Folder probe and use its own strict process/resource guard.
"""
from __future__ import annotations

import ctypes
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import stat
import struct
import tomllib
from types import MappingProxyType
from typing import Mapping
from xml.sax.saxutils import quoteattr


SCHEMA = "slrusted-windows-llvm-profile-v1"
TARGET = "x86_64-pc-windows-msvc"
VERSIONS = {
    "llvm": "23.1.7",
    "rust": "1.99.1",
    "msvc": "14.44.35207",
    "windows_sdk": "10.0.26100.0",
    "dotnet_sdk": "8.0.428",
}
# Executables from the qualified official LLVM Windows x64 distribution.
# This is a fixed experimental profile, not a version discovery or updater.
REVIEWED_LLVM_SHA256 = {
    "clang-cl": "91be9fca29b5750b4e407f530cc81b4f29783721a1818fdd14a288c78ef164d8",
    "llvm-lib": "0e3e2d741e80510b8eb71d3bcd58f230e19cc35fe82cc7116ebdceb250471b62",
    "lld-link": "2e75d9e8845917c36f73233d0fc6b3f7fca6d6e0423ed452dc54ede81feb9a6c",
}
ROOT_NAMES = frozenset({
    "llvm_bin", "rustup_home", "cargo_home", "msvc_root", "windows_sdk",
    "dotnet_root", "git_bin", "python_bin", "windows_root", "program_files",
    "program_files_x86", "program_data", "public", "nuget_cache",
})
TOOL_NAMES = frozenset({
    "clang-cl", "llvm-lib", "lld-link", "cargo", "rustc", "rustfmt",
    "cargo-fmt", "cargo-clippy", "clippy-driver", "rustup", "git", "python",
    "dotnet", "rc",
})
SDK_PINS = frozenset({
    "vcruntime-header", "vcruntime-lib", "windows-header", "ucrt-header",
    "kernel32-lib", "ucrt-lib", "nuget-common", "nuget-build-tasks",
    "nuget-configuration",
})
SHA256 = re.compile(r"[0-9a-f]{64}")
FORBIDDEN_PATH = ("cl.exe", "link.exe", "lib.exe", "vctip.exe")
MACHINE_FOLDERS = {
    "windows_root": "F38BF404-1D43-42F2-9305-67DE0B28FC23",
    "program_files": "905E63B6-C1BF-494E-B29C-65B732D3D21A",
    "program_files_x86": "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E",
    "program_data": "62AB5D82-FDC1-4DC3-A9DD-070D1D495D97",
    "public": "DFDF76A2-C82A-4D63-906A-5644AC457385",
}
USER_PROFILE = "5E6C858F-0E22-4760-9AFE-EA3317B67173"


class ProfileError(RuntimeError):
    """The experimental profile failed closed."""


def need(ok: bool, message: str) -> None:
    if not ok:
        raise ProfileError(message)


def require_windows() -> None:
    need(os.name == "nt" and struct.calcsize("P") == 8
         and platform.machine().lower() in ("amd64", "x86_64"),
         "experimental profile requires native Windows x86-64")


def hash_file(path: Path) -> str:
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def canonical(path: Path, *, directory: bool) -> Path:
    """Only existing, absolute local paths with no reparse point at any level."""
    path = Path(path)
    text = str(path)
    need(path.is_absolute() and re.fullmatch(r"[A-Za-z]:", path.drive)
         and not any(ch in text for ch in ("\0", "\r", "\n", ";"))
         and ".." not in path.parts,
         "path must be canonical, absolute, local and separator-safe")
    try:
        resolved = path.resolve(strict=True)
        need(resolved == path, "noncanonical path")
        for parent in (path, *path.parents):
            st = parent.lstat()
            need(not stat.S_ISLNK(st.st_mode)
                 and not getattr(st, "st_file_attributes", 0)
                 & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400),
                 "reparse point is not allowed in profile path")
        need(path.is_dir() if directory else path.is_file(),
             "profile path has the wrong file type")
    except OSError as exc:
        raise ProfileError("required profile path unavailable") from exc
    return path


def pin(path: Path, digest: str) -> None:
    need(isinstance(digest, str) and SHA256.fullmatch(digest) is not None,
         "invalid SHA-256 pin")
    canonical(path, directory=False)
    need(hash_file(path) == digest, f"SHA-256 mismatch: {path.name}")


def json_object(raw: bytes) -> dict:
    def pairs(items):
        result = {}
        for key, value in items:
            need(key not in result, "duplicate JSON key")
            result[key] = value
        return result

    try:
        result = json.loads(raw, object_pairs_hook=pairs)
    except (ValueError, UnicodeError) as exc:
        raise ProfileError("invalid profile JSON") from exc
    need(isinstance(result, dict), "profile must be an object")
    return result


@dataclass(frozen=True)
class Profile:
    roots: Mapping[str, Path]
    versions: Mapping[str, str]
    manifest_sha256: str
    files: Mapping[str, Path]
    sha256: Mapping[str, str]
    nuget_files: Mapping[str, str]

    def tool(self, name: str) -> Path:
        need(name in TOOL_NAMES, "unknown profile tool")
        return self.files[name]

    def verify_files(self) -> None:
        for name, path in self.files.items():
            pin(path, self.sha256[name])
        for rel, digest in self.nuget_files.items():
            pin(nuget_path(self.roots["nuget_cache"], rel), digest)


def nuget_path(root: Path, relative: str) -> Path:
    need(isinstance(relative, str) and relative and "\\" not in relative
         and ":" not in relative and "\0" not in relative
         and "\r" not in relative and "\n" not in relative,
         "NuGet pin must be a relative POSIX file path")
    part = PurePosixPath(relative)
    need(not part.is_absolute() and ".." not in part.parts
         and part.as_posix() == relative and relative != ".",
         "NuGet pin path escape or noncanonical relative name")
    path = root.joinpath(*part.parts)
    canonical(path, directory=False)
    need(path.is_relative_to(root), "NuGet input escaped cache")
    return path


def expected_files(roots: Mapping[str, Path]) -> dict[str, Path]:
    llvm = roots["llvm_bin"]
    rust = roots["rustup_home"] / "toolchains" / (VERSIONS["rust"] + "-" + TARGET) / "bin"
    msvc = roots["msvc_root"]
    sdk = roots["windows_sdk"]
    sdk_version = VERSIONS["windows_sdk"]
    dotnet = roots["dotnet_root"]
    managed = dotnet / "sdk" / VERSIONS["dotnet_sdk"]
    return {
        **{n: llvm / (n + ".exe") for n in ("clang-cl", "llvm-lib", "lld-link")},
        **{n: rust / (n + ".exe") for n in
           ("cargo", "rustc", "rustfmt", "cargo-fmt", "cargo-clippy", "clippy-driver")},
        "rustup": roots["cargo_home"] / "bin" / "rustup.exe",
        "git": roots["git_bin"] / "git.exe",
        "python": roots["python_bin"] / "python.exe",
        "dotnet": dotnet / "dotnet.exe",
        "rc": sdk / "bin" / sdk_version / "x64" / "rc.exe",
        "vcruntime-header": msvc / "include" / "vcruntime.h",
        "vcruntime-lib": msvc / "lib" / "x64" / "vcruntime.lib",
        "windows-header": sdk / "Include" / sdk_version / "um" / "Windows.h",
        "ucrt-header": sdk / "Include" / sdk_version / "ucrt" / "stdio.h",
        "kernel32-lib": sdk / "Lib" / sdk_version / "um" / "x64" / "kernel32.lib",
        "ucrt-lib": sdk / "Lib" / sdk_version / "ucrt" / "x64" / "ucrt.lib",
        "nuget-common": managed / "NuGet.Common.dll",
        "nuget-build-tasks": managed / "NuGet.Build.Tasks.dll",
        "nuget-configuration": managed / "NuGet.Configuration.dll",
    }


def load_profile(manifest: Path, manifest_sha256: str) -> Profile:
    """Load an operator-approved, independently pinned local manifest."""
    require_windows()
    canonical(manifest, directory=False)
    need(isinstance(manifest_sha256, str) and SHA256.fullmatch(manifest_sha256),
         "explicit lowercase manifest SHA-256 required")
    raw = manifest.read_bytes()
    need(hashlib.sha256(raw).hexdigest() == manifest_sha256,
         "manifest SHA-256 mismatch")
    data = json_object(raw)
    need(set(data) == {"schema", "target", "versions", "roots", "files", "nuget_files"}
         and data["schema"] == SCHEMA and data["target"] == TARGET
         and data["versions"] == VERSIONS,
         "unsupported experimental profile/target/version")
    need(isinstance(data["roots"], dict) and set(data["roots"]) == ROOT_NAMES
         and all(isinstance(v, str) for v in data["roots"].values()),
         "exact local root roster required")
    roots = {k: canonical(Path(v), directory=True) for k, v in data["roots"].items()}
    msvc = roots["msvc_root"]
    need(tuple(x.casefold() for x in msvc.parts[-4:]) ==
         ("vc", "tools", "msvc", VERSIONS["msvc"]),
         "MSVC headers/libraries must come from the selected exact VC toolset")
    expected = expected_files(roots)
    need(set(expected) == TOOL_NAMES | SDK_PINS
         and isinstance(data["files"], dict) and set(data["files"]) == set(expected),
         "exact tool and SDK anchor file roster required")
    files = {}
    digests = {}
    for name, row in data["files"].items():
        need(isinstance(row, dict) and set(row) == {"path", "sha256"}
             and isinstance(row["path"], str),
             "invalid pinned file entry")
        path = canonical(Path(row["path"]), directory=False)
        need(path == expected[name], f"unexpected tool or SDK file path: {name}")
        digest = row["sha256"]
        if name in REVIEWED_LLVM_SHA256:
            need(digest == REVIEWED_LLVM_SHA256[name], "unqualified LLVM executable digest")
        pin(path, digest)
        files[name] = path
        digests[name] = digest
    nuget = data["nuget_files"]
    need(isinstance(nuget, dict) and 0 < len(nuget) <= 100000,
         "explicit local NuGet input pins required")
    # Windows path equality is case-insensitive; do not allow alias entries.
    need(all(isinstance(k, str) for k in nuget)
         and len({k.casefold() for k in nuget}) == len(nuget),
         "duplicate case-insensitive NuGet input path")
    for rel, digest in nuget.items():
        pin(nuget_path(roots["nuget_cache"], rel), digest)
    return Profile(MappingProxyType(roots), MappingProxyType(dict(VERSIONS)),
                   manifest_sha256, MappingProxyType(files),
                   MappingProxyType(digests), MappingProxyType(dict(nuget)))


def known_folder(guid: str) -> Path:
    """Current-token documented API, flags 0, no directory creation."""
    import uuid
    from ctypes import wintypes

    require_windows()
    value = (ctypes.c_ubyte * 16).from_buffer_copy(uuid.UUID(guid).bytes_le)
    shell = ctypes.WinDLL("shell32", use_last_error=True)
    ole = ctypes.WinDLL("ole32")
    call = shell.SHGetKnownFolderPath
    call.argtypes = [ctypes.c_void_p, wintypes.DWORD, wintypes.HANDLE,
                     ctypes.POINTER(ctypes.c_void_p)]
    call.restype = ctypes.c_long
    free = ole.CoTaskMemFree
    free.argtypes = [ctypes.c_void_p]
    free.restype = None
    ptr = ctypes.c_void_p()
    hr = call(ctypes.byref(value), 0, None, ctypes.byref(ptr))
    try:
        need(hr == 0 and ptr.value, f"Known Folder unavailable: 0x{hr & 0xffffffff:08x}")
        return Path(ctypes.wstring_at(ptr))
    finally:
        if ptr.value:
            free(ptr)


def source_versions(source: Path) -> None:
    try:
        rust_path = canonical(source / "rust-toolchain.toml", directory=False)
        managed_path = canonical(source / "slforge" / "global.json", directory=False)
        rust = tomllib.loads(rust_path.read_text(encoding="utf-8"))
        managed = json_object(managed_path.read_bytes())["sdk"]
        need(rust["toolchain"]["channel"] == VERSIONS["rust"]
             and managed["version"] == VERSIONS["dotnet_sdk"]
             and managed["rollForward"].lower() == "disable"
             and managed["allowPrerelease"] is False,
             "source Rust/.NET SDK pin differs from experimental profile")
    except (OSError, KeyError, TypeError, ValueError, AttributeError) as exc:
        raise ProfileError("source toolchain pins unavailable") from exc


def reject_configs(source: Path, cargo_home: Path) -> None:
    def absent(path: Path) -> bool:
        try:
            path.lstat()
        except FileNotFoundError:
            return True
        return False

    for root in (source, *source.parents):
        folder = root / ".cargo"
        if not absent(folder):
            canonical(folder, directory=True)
            for name in ("config", "config.toml"):
                need(absent(folder / name), "ambient ancestor Cargo configuration is not admitted")
    for name in ("config", "config.toml"):
        need(absent(cargo_home / name), "ambient Cargo home configuration is not admitted")


def path_list(paths: tuple[Path, ...]) -> str:
    return ";".join(str(canonical(p, directory=True)) for p in paths)


def first_executable(name: str, dirs: tuple[Path, ...]) -> Path | None:
    for directory in dirs:
        path = directory / name
        if path.exists() or path.is_symlink():
            return canonical(path, directory=False)
    return None


def below(a: Path, b: Path) -> bool:
    return a == b or a.is_relative_to(b)


def build_environment(profile: Profile, *, source: Path, target_dir: Path,
                      private_root: Path, jobs: int = 2) -> dict[str, str]:
    """Prepare a fresh private profile and return an exact child environment.

    Only writes the explicit empty private_root. Never updates os.environ,
    installs software, runs a subprocess, or changes project/global configs.
    """
    require_windows()
    need(type(jobs) is int and 1 <= jobs <= 2, "experimental profile permits 1–2 Cargo jobs")
    source = canonical(source, directory=True)
    target_dir = canonical(target_dir, directory=True)
    private_root = canonical(private_root, directory=True)
    r = profile.roots
    source_versions(source)
    profile.verify_files()
    reject_configs(source, r["cargo_home"])
    for name, guid in MACHINE_FOLDERS.items():
        need(canonical(known_folder(guid), directory=True) == r[name],
             f"manifest standard Windows directory differs: {name}")
    real_user = canonical(known_folder(USER_PROFILE), directory=True)
    # No user-profile or installed-tool locations for new output/cache.
    for writable in (target_dir, private_root):
        need(not any(below(writable, p) or below(p, writable)
                     for p in (source, real_user, *r.values())),
             "build output/profile overlaps source, user or installed/input root")
    need(not below(target_dir, private_root) and not below(private_root, target_dir),
         "private profile and Cargo target must be separate")
    need(not any(private_root.iterdir()), "private profile root must be fresh and empty")

    msvc = r["msvc_root"]
    sdk = r["windows_sdk"]
    sv = VERSIONS["windows_sdk"]
    vc = msvc.parents[2]
    sysdir = r["windows_root"] / "System32"
    rust = profile.tool("cargo").parent
    native_dirs = (
        r["dotnet_root"], r["llvm_bin"], sdk / "bin" / sv / "x64", sysdir,
        rust, r["git_bin"], r["python_bin"], profile.tool("rustup").parent,
    )
    path = path_list(native_dirs)
    for name in TOOL_NAMES:
        file = profile.tool(name)
        need(first_executable(file.name, native_dirs) == file,
             f"effective profile executable resolution differs: {name}")
    for name in FORBIDDEN_PATH:
        need(first_executable(name, native_dirs) is None,
             "MSVC fallback executable is present in experimental PATH")
    for name in (*FORBIDDEN_PATH, *(profile.tool(n).name for n in TOOL_NAMES)):
        need(not (source / name).exists() and not (source / name).is_symlink(),
             "executable shadow at checkout root")
    include = path_list((msvc / "include", sdk / "Include" / sv / "ucrt",
                         sdk / "Include" / sv / "um", sdk / "Include" / sv / "shared"))
    lib = path_list((msvc / "lib" / "x64", sdk / "Lib" / sv / "um" / "x64",
                     sdk / "Lib" / sv / "ucrt" / "x64"))
    libpath = path_list((msvc / "lib" / "x64",))
    cmd = canonical(sysdir / "cmd.exe", directory=False)

    home = private_root / "home"
    temp = private_root / "tmp"
    local = home / "AppData" / "Local"
    roaming = home / "AppData" / "Roaming"
    http_cache = private_root / "nuget-http"
    plugin_cache = private_root / "nuget-plugins"
    scratch = private_root / "nuget-scratch"
    for p in (local, roaming, temp, http_cache, plugin_cache, scratch):
        p.mkdir(parents=True, exist_ok=False)
        canonical(p, directory=True)
    config = private_root / "local-only.NuGet.Config"
    cache = r["nuget_cache"]
    with config.open("x", encoding="utf-8", newline="\n") as f:
        f.write("<configuration><packageSources><clear/><add key=\"local-only\" value="
                + quoteattr(str(cache)) +
                "/></packageSources><fallbackPackageFolders><clear/></fallbackPackageFolders>"
                "</configuration>\n")
    canonical(config, directory=False)

    e = {
        "SYSTEMROOT": str(r["windows_root"]), "WINDIR": str(r["windows_root"]),
        "SYSTEMDRIVE": r["windows_root"].drive, "COMSPEC": str(cmd),
        "PATHEXT": ".COM;.EXE;.BAT;.CMD", "OS": "Windows_NT",
        "PROCESSOR_ARCHITECTURE": "AMD64", "NUMBER_OF_PROCESSORS": str(os.cpu_count() or 1),
        "ProgramFiles": str(r["program_files"]),
        "ProgramFiles(x86)": str(r["program_files_x86"]),
        "ProgramW6432": str(r["program_files"]),
        "ProgramData": str(r["program_data"]), "ALLUSERSPROFILE": str(r["program_data"]),
        "PUBLIC": str(r["public"]),
        "HOME": str(home), "USERPROFILE": str(home), "APPDATA": str(roaming),
        "LOCALAPPDATA": str(local), "TEMP": str(temp), "TMP": str(temp), "TMPDIR": str(temp),
        "PATH": path, "INCLUDE": include, "LIB": lib, "LIBPATH": libpath,
        "VSLANG": "1033", "VCToolsInstallDir": str(msvc), "VCToolsVersion": VERSIONS["msvc"],
        "VCINSTALLDIR": str(vc), "VSINSTALLDIR": str(vc.parent),
        "WindowsSdkDir": str(sdk), "WindowsSDKVersion": sv + "\\",
        "UniversalCRTSdkDir": str(sdk), "UCRTVersion": sv,
        "VSCMD_ARG_HOST_ARCH": "x64", "VSCMD_ARG_TGT_ARCH": "x64",
        "RUSTUP_HOME": str(r["rustup_home"]), "CARGO_HOME": str(r["cargo_home"]),
        "CARGO_TARGET_DIR": str(target_dir), "CARGO_NET_OFFLINE": "true",
        "CARGO_BUILD_JOBS": str(jobs), "CARGO_TERM_VERBOSE": "true",
        "CC_ENABLE_DEBUG_OUTPUT": "1", "CARGO_INCREMENTAL": "0",
        "CARGO_TERM_COLOR": "never",
        "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER": str(profile.tool("lld-link")),
        "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "NUL", "GIT_ATTR_NOSYSTEM": "1",
        "SLRUSTED_PYTHON": str(profile.tool("python")), "PYTHONDONTWRITEBYTECODE": "1",
        "DOTNET_ROOT": str(r["dotnet_root"]), "DOTNET_ROOT_X64": str(r["dotnet_root"]),
        "DOTNET_MULTILEVEL_LOOKUP": "0", "DOTNET_CLI_HOME": str(home),
        "DOTNET_CLI_TELEMETRY_OPTOUT": "1", "DOTNET_NOLOGO": "1",
        "MSBUILDDISABLENODEREUSE": "1", "UseSharedCompilation": "false",
        "NUGET_PACKAGES": str(cache), "NUGET_HTTP_CACHE_PATH": str(http_cache),
        "NUGET_PLUGINS_CACHE_PATH": str(plugin_cache), "NUGET_SCRATCH": str(scratch),
        "RestoreConfigFile": str(config), "RestoreSources": str(cache),
        "RestorePackagesPath": str(cache), "RestoreFallbackFolders": "",
        "RestoreAdditionalProjectSources": "", "RestoreAdditionalProjectFallbackFolders": "",
        "DisableImplicitNuGetFallbackFolder": "true", "RestoreIgnoreFailedSources": "false",
        # Offline, no remote audit claim. The caller still validates actual restore graphs.
        "NuGetAudit": "false",
    }
    for suffix in (TARGET, TARGET.replace("-", "_")):
        for key, tool in (("CC", "clang-cl"), ("CXX", "clang-cl"), ("AR", "llvm-lib")):
            e[f"{key}_{suffix}"] = str(profile.tool(tool))
    # cc concatenates flag sources, so only ONE target spelling per flags key.
    e[f"CFLAGS_{TARGET}"] = "--no-default-config"
    e[f"CXXFLAGS_{TARGET}"] = "--no-default-config"
    return e


# Fresh process, no global changes. Do not inspect mismatching actual user paths.
KNOWN_FOLDER_PROBE = r"""
import ctypes,json,pathlib,stat,sys,uuid
from ctypes import wintypes
shell=ctypes.WinDLL('shell32',use_last_error=True);ole=ctypes.WinDLL('ole32')
call=shell.SHGetKnownFolderPath
call.argtypes=[ctypes.c_void_p,wintypes.DWORD,wintypes.HANDLE,ctypes.POINTER(ctypes.c_void_p)]
call.restype=ctypes.c_long
free=ole.CoTaskMemFree;free.argtypes=[ctypes.c_void_p];free.restype=None
results={}
for name,guid,expected in (
    ('local','F1B32785-6FBA-4FCF-9D55-7B8E7F157091',sys.argv[1]),
    ('roaming','3EB685DB-65F9-4CF6-A03A-E3EF65729F3D',sys.argv[2])):
    value=(ctypes.c_ubyte*16).from_buffer_copy(uuid.UUID(guid).bytes_le)
    out=ctypes.c_void_p();hr=call(ctypes.byref(value),0,None,ctypes.byref(out));ok=False
    try:
        if hr==0 and out.value:
            actual=pathlib.Path(ctypes.wstring_at(out));want=pathlib.Path(expected)
            if actual==want and want.is_absolute() and want.resolve(strict=True)==want and want.is_dir():
                ok=all(not p.is_symlink() and not getattr(p.lstat(),'st_file_attributes',0)&stat.FILE_ATTRIBUTE_REPARSE_POINT for p in (want,*want.parents))
    finally:
        if out.value:free(out)
    results[name]={'hresult':format(hr & 0xffffffff,'08x'),'exact_private':ok}
ok=all(v['exact_private'] for v in results.values())
print(json.dumps({'status':'PASS' if ok else 'HOLD_KNOWNFOLDER','current_token':True,'flags':0,'folders':results},sort_keys=True))
sys.exit(0 if ok else 1)
"""


def known_folder_command(profile: Profile, env: Mapping[str, str]) -> list[str]:
    """Return a fresh exact Python probe; caller owns strict execution/receipt."""
    pin(profile.tool("python"), profile.sha256["python"])
    home = canonical(Path(env["USERPROFILE"]), directory=True)
    local = canonical(Path(env["LOCALAPPDATA"]), directory=True)
    roaming = canonical(Path(env["APPDATA"]), directory=True)
    need(local == home / "AppData" / "Local" and roaming == home / "AppData" / "Roaming",
         "private Known Folder environment mismatch")
    return [str(profile.tool("python")), "-I", "-B", "-c",
            KNOWN_FOLDER_PROBE, str(local), str(roaming)]
