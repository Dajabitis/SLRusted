"""Verify the immutable application inputs of an explicitly configured local boot comparison."""
import hashlib
import json
import os
from pathlib import PurePosixPath
import re
import stat


def unique_object(items):
    result = {}
    for key, value in items:
        if key in result:
            raise ValueError(f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def read_object(raw):
    return json.loads(raw, object_pairs_hook=unique_object)


def expect_keys(value, keys, label):
    if not isinstance(value, dict) or set(value) != set(keys):
        raise ValueError(f"{label}: expected exactly {', '.join(sorted(keys))}")


def sha(path):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or (
        getattr(info, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0)
    ):
        raise ValueError(f"{path}: expected a regular file, not a link or reparse point")
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_file(path, expected):
    if not isinstance(expected, str) or re.fullmatch(r"[a-f0-9]{64}", expected) is None:
        raise ValueError(f"{path}: expected a lowercase SHA-256 pin")
    actual = sha(path)
    if actual != expected:
        raise ValueError(f"{path}: SHA-256 mismatch (expected {expected}, found {actual})")


def verify_managed_product(host, name, pins):
    """Use only the flat, framework-dependent output of these application projects."""
    if host.name != name:
        raise ValueError(f"{host}: expected managed entry point named {name}")
    files = {path.name: path for path in host.parent.iterdir()}
    if not isinstance(pins, dict):
        raise ValueError(f"{host.parent}: expected a managed file pin object")
    missing, unpinned = sorted(pins.keys() - files.keys()), sorted(files.keys() - pins.keys())
    if missing or unpinned:
        raise ValueError(f"{host.parent}: managed inventory mismatch "
                         f"(missing {len(missing)}: {missing[:8]}; unpinned {len(unpinned)}: {unpinned[:8]})")
    if len({key.casefold() for key in files}) != len(files):
        raise ValueError(f"{host.parent}: ambiguous managed filenames")
    stem = host.stem
    deps, config = f"{stem}.deps.json", f"{stem}.runtimeconfig.json"
    essential = {name, "SLForge.SDK.dll", deps, config}
    if not essential <= files.keys():
        raise ValueError(f"{host.parent}: missing application inputs {sorted(essential - files.keys())}")
    if any(key.lower().endswith(".runtimeconfig.dev.json") for key in files):
        raise ValueError(f"{host.parent}: development probing configs are not allowed")
    for filename, path in files.items():
        verify_file(path, pins[filename])

    runtimeconfig = read_object(files[config].read_bytes())
    options = runtimeconfig.get("runtimeOptions") if isinstance(runtimeconfig, dict) else None
    if not isinstance(options, dict) or options.get("additionalProbingPaths"):
        raise ValueError(f"{host.parent}: external application dependency probing is not allowed")
    properties = options.get("configProperties", {})
    external = {"APP_CONTEXT_DEPS_FILES", "APP_PATHS", "APP_NI_PATHS", "NATIVE_DLL_SEARCH_DIRECTORIES",
                "PLATFORM_RESOURCE_ROOTS", "PROBING_DIRECTORIES", "STARTUP_HOOKS", "TRUSTED_PLATFORM_ASSEMBLIES"}
    if not isinstance(properties, dict) or any(key.upper() in external for key in properties):
        raise ValueError(f"{host.parent}: custom application probing/startup properties are not allowed")

    metadata = read_object(files[deps].read_bytes())
    try:
        # Project-local assets must really be present; a matching deps file alone
        # would not prevent the loader from resolving a missing SDK elsewhere.
        target = metadata["targets"][metadata["runtimeTarget"]["name"]]
    except (KeyError, TypeError) as error:
        raise ValueError(f"{host.parent}: unrecognized .deps.json runtime target") from error
    if not isinstance(target, dict):
        raise ValueError(f"{host.parent}: invalid runtime target")
    assets = set()
    for library in target.values():
        if not isinstance(library, dict) or any(library.get(key) for key in ("native", "resources", "runtimeTargets")):
            raise ValueError(f"{host.parent}: only flat managed application dependencies are supported here")
        rows = library.get("runtime", {})
        if not isinstance(rows, dict) or not rows.keys() <= files.keys():
            raise ValueError(f"{host.parent}: a runtime asset is not in the pinned product")
        assets.update(rows)
    if not {name, "SLForge.SDK.dll"} <= assets:
        raise ValueError(f"{host.parent}: selected runtime target omits the entry point or SDK")


def verify_inputs(manifest, native, hosts, data, required_data):
    expect_keys(manifest, {"version", "native", "managed", "data"}, "input manifest")
    if type(manifest["version"]) is not int or manifest["version"] != 1:
        raise ValueError("input manifest: unsupported version")
    expect_keys(manifest["native"], native, "native pins")
    expect_keys(manifest["managed"], hosts, "managed pins")
    expect_keys(manifest["data"], required_data, "game data pins")
    for name, path in native.items():
        verify_file(path, manifest["native"][name])
    for case, (host, entrypoint) in hosts.items():
        verify_managed_product(host, entrypoint, manifest["managed"][case])
    for name in sorted(required_data):
        path = data.joinpath(*PurePosixPath(name).parts)
        if not path.resolve(strict=True).is_relative_to(data):
            raise ValueError(f"{path}: data input escapes the selected data root")
        verify_file(path, manifest["data"][name])


def boot_environment():
    env = dict(os.environ)
    exact = {"DOTNET_ADDITIONAL_DEPS", "DOTNET_SHARED_STORE", "DOTNET_STARTUP_HOOKS",
             "CORECLR_ENABLE_PROFILING", "COR_ENABLE_PROFILING", "LD_PRELOAD", "DYLD_INSERT_LIBRARIES"}
    # These settings can load app code or dependency catalogs outside the pinned sets.
    disallowed = sorted(name for name, value in env.items() if value and
                        (name.upper() in exact or name.upper().startswith(("CORECLR_PROFILER", "COR_PROFILER"))))
    if disallowed:
        raise ValueError("External boot overrides are not allowed: " + ", ".join(disallowed))
    return env
