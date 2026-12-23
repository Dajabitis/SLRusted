#!/usr/bin/env python3
"""Offline, private seven-file PB2 data admission; not a release packager."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import stat
import sys
import tempfile

BUILD = "27538155"
VERSION = "15.0.0-public-beta-2-78f82a89"
INVENTORY = "806784f116f23433e70e079418ac9c6216af2b4dbf5f7b1cf153b91d052ebd2e"
SCHEMA = "schema/schema.json"
IDS = "world/identities.json"
# These are existing, independently reviewed private export receipt digests.
ORDINARY = {
    "geometry-only-retry1": ("59d6791bde13f66b8ccd79594ff30bc948bab9ffff37c1ca5af854ce420c7116",
                             ("world/mapgen.json", "world/colliders.json", "world/elevators.json")),
    "facility-items-lockers-only": ("1ecb2348ef745e7e74b4598c517fd71da050ac739d5602fb97b1d57deaaff41c", ("world/items.json",)),
    "roles-only": ("df4c2908f8e39d5ab26205dfa315eda0a74c367562c70bbc2b99ae72893e038e", ("world/roles.json",)),
}
# Enroll ONLY after independent validation of a legitimate same-build complete pair
# against authoritative current source. No trust-on-first-use or command-line override.
REVIEWED_AUTHORITY_SHA256 = None


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest_file(path, output=None):
    if output is not None:
        output.parent.mkdir(exist_ok=True, parents=True)
    hasher, size = hashlib.sha256(), 0
    with path.open("rb") as src:
        dst = output.open("xb") if output is not None else None
        try:
            while chunk := src.read(1024 * 1024):
                hasher.update(chunk)
                size += len(chunk)
                if dst is not None:
                    dst.write(chunk)
        finally:
            if dst is not None:
                dst.close()
    return {"size": size, "sha256": hasher.hexdigest()}


def pairs(rows):
    data = {}
    for key, value in rows:
        require(key not in data, "duplicate JSON key")
        data[key] = value
    return data


def pinned_json(path, expected):
    raw = path.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == expected, "receipt SHA mismatch: " + path.name)
    return json.loads(raw, object_pairs_hook=pairs)


def fixed_input(root, rel):
    # All rel names are program-owned constants; remote absolute receipt paths are never used for IO.
    p = root
    for part in Path(rel).parts:
        p = p / part
        s = p.lstat()
        require(not stat.S_ISLNK(s.st_mode) and not (getattr(s, "st_file_attributes", 0) & 1024),
                "link/reparse input refused: " + rel)
    require(p.is_file(), "not a regular input: " + rel)
    return p


def check_leaf(meta, name):
    require(type(meta) is dict and type(meta.get("size")) is int and meta["size"] > 0
            and re.fullmatch(r"[a-fA-F0-9]{64}", str(meta.get("sha256", ""))) is not None,
            "invalid receipt leaf: " + name)
    return {"size": meta["size"], "sha256": meta["sha256"].lower()}


def inspect_pair(path, name):
    # Untrusted inputs never reach here: pin bytes first. Shallow required families
    # only. This check is not independent proof of content or gameplay completeness.
    obj = json.loads(path.read_bytes(), object_pairs_hook=pairs)
    require(isinstance(obj, dict) and obj.get("complete_runtime", True) is True,
            "partial runtime input: " + name)
    shape = ({"messages": list, "behaviours": list, "writers": dict, "generated_writers": dict}
             if name == SCHEMA else {"scene": list, "prefabs": list, "nested": list})
    require(all(isinstance(obj.get(k), t) and obj[k] for k, t in shape.items()),
            "empty or absent required family: " + name)


def publish_new(stage, dest):
    if os.name == "nt":
        os.rename(stage, dest)  # Windows does not overwrite existing names.
    elif sys.platform.startswith("linux"):
        import ctypes
        libc = ctypes.CDLL(None, use_errno=True)
        rename = getattr(libc, "renameat2", None)
        require(rename is not None, "atomic no-replace rename unavailable")
        rename.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
        if rename(-100, os.fsencode(stage), -100, os.fsencode(dest), 1) != 0:
            err = ctypes.get_errno()
            raise OSError(err, os.strerror(err), dest)
    else:
        raise ValueError("atomic no-replace staging unsupported on this platform")


def admit(root, inventory, authority=None, dest=None, *, ordinary=ORDINARY,
          inventory_pin=INVENTORY, trusted=REVIEWED_AUTHORITY_SHA256):
    require(digest_file(inventory)["sha256"] == inventory_pin, "source inventory SHA mismatch")
    root = root.resolve(strict=True)
    expected, inputs, provenance = {}, {}, {}
    for scope, (pin, files) in ordinary.items():
        rec = pinned_json(fixed_input(root, scope + "/receipt.json"), pin)
        for name in files:
            parts = (*PureWindowsPath(scope).parts, *PureWindowsPath(name).parts)
            rows = [r for r in rec["files"] if PureWindowsPath(r["path"]).parts[-len(parts):] == parts]
            require(len(rows) == 1, "missing or ambiguous receipt leaf: " + name)
            expected[name] = check_leaf(rows[0], name)
            inputs[name] = fixed_input(root, scope + "/" + name)
            provenance[name] = {"receipt": scope, "receipt_sha256": pin}
    if authority is not None and trusted:
        authority = authority.resolve(strict=True)
        a = pinned_json(fixed_input(authority, "authority.json"), trusted)
        require(a.get("format") == "slrusted-private-pb2-authority-v1"
                and a.get("version") == VERSION and a.get("steam_build") == BUILD
                and a.get("source_inventory_sha256") == inventory_pin
                and a.get("complete_runtime_pair") is True
                and isinstance(a.get("source_reference"), str) and a["source_reference"].strip()
                and a.get("approved_private_use") is True
                and set(a.get("files", {})) == {SCHEMA, IDS}, "unqualified authority receipt")
        for name in (SCHEMA, IDS):
            expected[name] = check_leaf(a["files"][name], name)
            inputs[name] = fixed_input(authority, name)
            provenance[name] = {"receipt": "same-build-authority", "receipt_sha256": trusted}
    missing = [k for k in (SCHEMA, IDS) if k not in inputs]
    temp = None
    if dest is not None and not missing:
        dest = dest.absolute()
        require(not os.path.lexists(dest), "destination must be new")
        require(dest.parent.is_dir(), "destination parent must exist")
        temp = Path(tempfile.mkdtemp(prefix=".pb2-private-", dir=dest.parent))
    try:
        for name, f in inputs.items():
            actual = digest_file(f, temp / "data" / name if temp is not None else None)
            require(actual == expected[name], "input SHA/size mismatch: " + name)
            if name in (SCHEMA, IDS):
                inspect_pair(temp / "data" / name if temp is not None else f, name)
        report = {"format": "slrusted-private-pb2-admission-v1", "version": VERSION,
                  "steam_build": BUILD, "source_inventory_sha256": inventory_pin,
                  "status": "BLOCKED" if missing else ("STAGED" if dest else "INPUTS_VERIFIED"),
                  "unadmitted": missing,
                  "files": {n: dict(**expected[n], **provenance[n]) for n in sorted(inputs)},
                  "server_boot_tested": False, "redistributable": False}
        if temp is not None:
            # Hashes of the copied bytes, not a separate path check on mutable inputs.
            (temp / "provenance.json").write_text(json.dumps(report, sort_keys=True, indent=2) + "\n",
                                                  encoding="utf-8")
            require(not os.path.lexists(dest), "destination appeared during verification")
            publish_new(temp, dest)
            temp = None
        return report
    finally:
        if temp is not None:
            shutil.rmtree(temp)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory", required=True, type=Path, help="reviewed exact private PB2 inventory")
    parser.add_argument("--ordinary-root", required=True, type=Path)
    parser.add_argument("--authority-root", type=Path, help="directory of an independently enrolled complete pair")
    parser.add_argument("--destination", type=Path, help="new private staging directory, never a release archive")
    args = parser.parse_args()
    try:
        report = admit(args.ordinary_root, args.inventory, args.authority_root, args.destination)
        print(json.dumps(report, indent=2, sort_keys=True))
        return 2 if report["unadmitted"] else 0
    except (OSError, ValueError, KeyError, TypeError) as err:
        print(json.dumps({"status": "REJECTED", "error": str(err)}))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
