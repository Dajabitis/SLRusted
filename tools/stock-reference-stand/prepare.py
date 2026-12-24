"""Prepare or verify a fresh local stock server copy. Never execute it or accept its EULA."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat

SETTINGS = {
    "server_ip": "127.0.0.1", "ipv4_bind_ip": "127.0.0.1", "ipv6_bind_ip": "::1",
    "online_mode": "false", "forward_ports": "false", "enable_query": "false",
    "query_bind_ip1": "127.0.0.1", "query_bind_ip2": "::1"
}

def check(ok, error):
    if not ok:
        raise ValueError(error)

def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()

def safe_rel(value):
    p = PurePosixPath(value)
    check(value == p.as_posix() and not p.is_absolute() and p.parts and
          all(re.fullmatch(r"[A-Za-z0-9_+.() -]+", x) and x not in (".", "..") and not x.endswith((" ", "."))
              and not re.fullmatch(r"(?i)(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\..*)?", x) for x in p.parts),
          f"Invalid relative path: {value!r}")
    return p

def clean_path(path):
    for p in (path, *path.parents):
        if p.exists() or p.is_symlink():
            st = p.lstat()
            check(not stat.S_ISLNK(st.st_mode) and not (getattr(st,"st_file_attributes",0) & 0x400),f"Link or reparse point: {p}")

def load_pinned_manifest(file, pin):
    clean_path(file)
    check(re.fullmatch("[0-9a-f]{64}", pin) and digest(file)==pin, "Unreviewed source manifest")
    manifest = json.loads(file.read_bytes())
    check(isinstance(manifest,list) and 0 < len(manifest) <= 100000,"Invalid manifest count")
    result={}; folded=set()
    for row in manifest:
        rel=safe_rel(row["path"]).as_posix()
        check(rel.casefold() not in folded,"Duplicate path")
        folded.add(rel.casefold())
        check(type(row["bytes"]) is int and row["bytes"]>=0 and re.fullmatch("[0-9a-f]{64}",row["sha256"]), "Invalid manifest row")
        result[rel]=(row["bytes"],row["sha256"])
    return result

def inventory(root):
    clean_path(root);check(root.is_dir(),f"Missing directory: {root}")
    entries=set()
    for current, dirs, files in os.walk(root,followlinks=False):
        for name in dirs+files:
            p=Path(current)/name;clean_path(p)
            rel=safe_rel(p.relative_to(root).as_posix()).as_posix()
            if name in files:
                check(p.is_file(),f"Not a regular file: {rel}");entries.add(rel)
    return entries

def verify(root,manifest,allow_generated=False):
    found=inventory(root); expected=set(manifest)
    check(not (expected-found),f"Missing pinned files: {sorted(expected-found)}")
    if not allow_generated:check(not (found-expected),f"Unreviewed files: {sorted(found-expected)}")
    for rel,(size,sha) in manifest.items():
        p=root/rel;check(p.stat().st_size==size and digest(p)==sha,f"Content differs: {rel}")
    return sorted(found-expected)

def configure(raw):
    seen=set(); result=[]
    for line in raw.splitlines(keepends=True):
        key=line.partition(b":")[0].decode("utf-8-sig")
        if key in SETTINGS:
            check(key not in seen,f"Duplicate config key: {key}");seen.add(key)
            end=b"\r\n" if line.endswith(b"\r\n") else b"\n" if line.endswith(b"\n") else b""
            line=f"{key}: {SETTINGS[key]}".encode()+end
        result.append(line)
    check(seen==set(SETTINGS),f"Unqualified gameplay template, missing keys: {set(SETTINGS)-seen}")
    return b"".join(result)

def prepare(source,profile,manifest,port,min_free):
    check(1024<=port<=65535 and min_free>=50,"Invalid port/disk reserve")
    clean_path(source);clean_path(profile);source=source.resolve();profile=profile.resolve()
    check(not profile.exists() and profile.parent.is_dir() and source not in profile.parents and profile not in source.parents,
          "Fresh sibling profile required, not the source tree")
    verify(source,manifest)
    check(shutil.disk_usage(profile.parent).free >= sum(n for n,_ in manifest.values())+min_free*2**30, "Disk reserve gate")
    for name in ("config_sharing","config_remoteadmin","config_gameplay"):
        check(f"ConfigTemplates/{name}.template.txt" in manifest,"Missing official config template")
    # Exclusive creation; a failed preparation is retained for diagnosis, never reused for launch.
    profile.mkdir(mode=0o700)
    with (profile/"PREPARING").open("x"):pass
    payload=profile/"payload";payload.mkdir()
    for rel in manifest:
        a=source/rel;b=payload/rel;b.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(a,b)
    verify(payload,manifest)
    cfg=profile/"home"/".config"/"SCP Secret Laboratory"
    destination=cfg/"config"/str(port);destination.mkdir(parents=True)
    for name in ("config_remoteadmin","config_sharing","config_gameplay"):
        raw=(payload/"ConfigTemplates"/(name+".template.txt")).read_bytes()
        (destination/(name+".txt")).write_bytes(configure(raw) if name=="config_gameplay" else raw)
    lab=cfg/"LabAPI";(lab/"plugins"/str(port)).mkdir(parents=True)
    (lab/f"LabApi-{port}.yml").write_bytes(b"dependency_paths:\n- $port\nplugin_paths:\n- $port\nload_unsupported_plugins: false\n")
    (profile/"deps").mkdir();(profile/"inputs").mkdir();(profile/"output").mkdir()
    (profile/"PREPARING").unlink()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode",choices=("check-source","prepare","post"));p.add_argument("--source",type=Path,required=True)
    p.add_argument("--manifest",type=Path,required=True);p.add_argument("--manifest-sha256",required=True)
    p.add_argument("--private-profile",type=Path);p.add_argument("--port",type=int,default=38621)
    p.add_argument("--min-free-gib",type=int,default=50)
    a=p.parse_args();m=load_pinned_manifest(a.manifest,a.manifest_sha256)
    if a.mode=="check-source":verify(a.source,m)
    elif a.mode=="prepare":
        if not a.private_profile:p.error("prepare requires --private-profile")
        prepare(a.source,a.private_profile,m,a.port,a.min_free_gib)
    else:
        if not a.private_profile:p.error("post requires --private-profile")
        verify(a.source,m);generated=verify(a.private_profile/"payload",m,True)
        print(json.dumps({"generated_paths":generated},ensure_ascii=True))
    print(f"{a.mode}: verified {len(m)} pinned original files; no stock launch")
if __name__=="__main__":main()
