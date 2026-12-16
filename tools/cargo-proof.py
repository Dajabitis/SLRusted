"""Gate selected Windows libtest runs against stale workspace artifacts. See docs/OPERATIONS.md."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib

TARGET = Path(r"D:\SLRusted-build-cache\target")
VERSION = "1.99.1"
SCHEMA = 2
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(*cmd):
    return subprocess.check_output(cmd, encoding="utf-8").strip()


def preflight():
    for drive, limit in (("C:/", 25), ("D:/", 50)):
        require(shutil.disk_usage(drive).free > limit * 2**30, f"low space on {drive}")


def environment():
    require(os.name == "nt" and TARGET.is_dir() and TARGET.resolve() == TARGET,
            "requires the existing native Windows shared target")
    require(Path(os.environ["CARGO_TARGET_DIR"]).resolve() == TARGET, "wrong target")
    # No inherited compiler adapters, foreign target config, custom launchers or injected flags.
    allowed = {"CARGO_TARGET_DIR", "CARGO_BUILD_JOBS", "RUST_LOG", "RUSTUP_TOOLCHAIN", "RUSTUP_HOME",
               "CARGO_HOME", "CARGO_NET_OFFLINE", "CARGO_TERM_COLOR"}
    for name in os.environ:
        if name.startswith(("RUST", "CARGO", "SLFORGE_", "GIT_CONFIG", "CFLAGS", "CXXFLAGS",
                            "CC_", "CXX_", "AR_", "LDFLAGS")) or name in {
                "LINK", "_LINK_", "CC", "CXX", "AR", "CL", "LIB", "LIBPATH", "OUT_DIR", "GIT_DIR",
                "SLRUSTED_GIT_COMMIT", "GIT_WORK_TREE", "GIT_INDEX_FILE"}:
            require(name in allowed, f"unsupported build/managed override: {name}")
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    for directory in [home, *(p / ".cargo" for p in (Path.cwd(), *Path.cwd().parents))]:
        for config in ("config.toml", "config"):
            require(not (directory / config).exists(), f"review Cargo config first: {directory / config}")
    os.environ.update(CARGO_BUILD_JOBS="2", RUSTUP_TOOLCHAIN=VERSION, CARGO_NET_OFFLINE="true",
                      CARGO_TERM_COLOR="never", SLRUSTED_STRICT_FIXTURES="1")
    versions = {name: read(name, "-Vv") for name in ("cargo", "rustc")}
    for name, value in versions.items():
        require(value.startswith(f"{name} {VERSION} ") and "host: x86_64-pc-windows-msvc" in value,
                "unexpected toolchain")
    for name in ("cargo", "rustc"):
        tool = Path(read("rustup", "which", name))
        versions[name + "_path"] = str(tool)
        versions[name + "_sha256"] = sha(tool)
    return versions


def snapshot(head, versions):
    root = Path.cwd()
    require(Path(read("git", "rev-parse", "--show-toplevel")).resolve() == root, "run from worktree root")
    require(read("git", "rev-parse", "HEAD") == head, "expected full HEAD does not match")
    require(not head.startswith(("5030e4ed", "f3e8a630")), "frozen RC")
    require(not read("git", "--no-optional-locks", "status", "--porcelain", "--untracked-files=normal"),
            "dirty or untracked inputs: commit first")
    files = read("git", "ls-files", "-v", "-z").rstrip("\0").split("\0")
    tracked = {}
    for entry in files:
        require(entry.startswith("H "), "unsupported sparse or assume-unchanged entry")
        path = root / entry[2:]
        require(path.resolve() == path and path.is_file(), f"indirect or missing source: {path}")
        tracked[path] = sha(path)
    digest = hashlib.sha256(json.dumps({str(p): h for p, h in tracked.items()}, sort_keys=True).encode())
    identity = dict(schema=SCHEMA, root=str(root), head=head, files=len(tracked),
                    source_sha256=digest.hexdigest(), tools=versions, target=str(TARGET),
                    guard_sha256=sha(Path(__file__)))
    return identity, tracked


def workspace(package, selector, tracked):
    # 'cargo metadata' has no --jobs option and does not compile. CARGO_BUILD_JOBS stays at 2.
    meta = json.loads(read("cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version=1"))
    require(Path(meta["workspace_root"]) == Path.cwd() and Path(meta["target_directory"]) == TARGET,
            "metadata points outside the selected workspace/target")
    packages = {p["name"]: p for p in meta["packages"]}
    require(package in packages, "package not in workspace")
    todo, seen, touch = [package], set(), set()
    while todo:
        name = todo.pop()
        if name in seen:
            continue
        seen.add(name)
        pkg = packages[name]
        require(Path(pkg["manifest_path"]) in tracked, "untracked manifest/path outside repo")
        for dep in pkg["dependencies"]:
            if dep.get("path"):
                require(not dep["rename"], "unsupported renamed workspace dependency")
                child = packages.get(dep["name"])
                require(child and Path(child["manifest_path"]) == Path(dep["path"]) / "Cargo.toml",
                        f"untracked local dependency: {dep['name']}")
                todo.append(dep["name"])
        for item in pkg["targets"]:
            kind = item["kind"][0]
            if (kind in ("lib", "proc-macro", "custom-build") or
                    name == package and (kind == "bin" or (kind, item["name"]) == selector)):
                source = Path(item["src_path"])
                require(source in tracked, f"untracked target: {source}")
                touch.add(source)
    return {p["id"]: p for p in packages.values()}, touch


def load_prior(path, digest, identity):
    if not path:
        require(not digest, "missing --reuse")
        return []
    encoded = path.read_bytes()
    require(digest and hashlib.sha256(encoded).hexdigest() == digest.lower(),
            "wrong or missing prior receipt SHA-256")
    proof = json.loads(encoded)
    require(proof["identity"] == identity and proof["status"] == "TEST_RUN_PROVEN",
            "prior receipt not for this exact source/guard/toolchain")
    return proof["units"]


def commands(stderr):
    """Recognize the pinned Windows cargo -vv format; never persist the full process environment in proof."""
    for line in stderr.splitlines():
        if line.lstrip().startswith("Running "):
            hit = re.search(r"\bset CARGO_MANIFEST_PATH=(.+?)&& ", line)
            if hit:
                yield Path(hit[1].strip('"')), line.rsplit("&& ", 1)[-1].rstrip(" \x60"), line


def registry_package(pkg_id, lock):
    """Match Cargo's crates.io package ID to an exact checked-in Cargo.lock record."""
    hit = re.fullmatch(r"registry\+https://github\.com/rust-lang/crates\.io-index#([\w-]+)@([\w.+-]+)",
                       pkg_id)
    if not hit:
        return None
    return next((p for p in lock if (p["name"], p["version"]) == hit.groups() and p.get("source") == REGISTRY
                 and re.fullmatch(r"[a-f0-9]{64}", p.get("checksum", ""))), None)


def registry_native(folder, package, cargo_home):
    """Verify a Windows import library against immutable locked archive bytes, without extracting anything."""
    require(package["name"] == "windows_x86_64_msvc", "unsupported registry native import crate")
    crate = f"{package['name']}-{package['version']}"
    require(folder.resolve() == folder and folder.name == "lib" and folder.parent.name == crate
            and re.fullmatch(r"index\.crates\.io-[a-f0-9]{16}", folder.parent.parent.name)
            and folder.parent.parent.parent == cargo_home / "registry" / "src",
            "unrecognized registry native import path")
    archive = cargo_home / "registry" / "cache" / folder.parent.parent.name / (crate + ".crate")
    require(archive.resolve() == archive and archive.is_file(), "missing or indirect registry archive")
    # Cargo.lock's SHA-256 binds both parsing and provenance to exactly the bytes read.
    contents = archive.read_bytes()
    require(hashlib.sha256(contents).hexdigest() == package["checksum"], "registry archive checksum mismatch")
    expected = {}
    prefix = f"{crate}/lib/"
    with tarfile.open(fileobj=io.BytesIO(contents), mode="r:gz") as src:
        for member in src:
            if member.name.startswith(prefix):
                name = member.name[len(prefix):]
                require(member.isfile() and re.fullmatch(r"[\w.-]+\.lib", name) and name not in expected,
                        "unexpected file in locked registry native lib directory")
                expected[name] = hashlib.file_digest(src.extractfile(member), "sha256").hexdigest()
    outputs = {}
    require(folder.is_dir() and expected and {p.name for p in folder.iterdir()} == set(expected),
            "registry native directory does not match archive")
    for name, digest in expected.items():
        path = folder / name
        require(path.resolve() == path and path.is_file() and sha(path) == digest,
                f"registry native library differs from archive: {path}")
        outputs[str(path)] = digest
    return outputs


def native_files(folder, producer):
    package, build_out = producer
    if folder != build_out:
        cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
        return registry_native(folder, package, cargo_home)
    require(package["name"] == "ring" and folder.name == "out" and folder.resolve() == folder
            and folder.parent.parent == TARGET / "debug" / "build"
            and re.fullmatch(r"ring-[a-f0-9]+", folder.parent.name), "unverified native build output")
    paths = [path for path in folder.iterdir() if path.suffix.lower() in (".a", ".lib", ".dll", ".obj", ".o")]
    require(all(path.resolve() == path and path.is_file() for path in paths), "indirect native build output")
    outputs = {path: sha(path) for path in paths}
    require(any(p.suffix in (".lib", ".a") for p in outputs), "missing ring library")
    return {str(p): h for p, h in outputs.items()}


def verify_invocation(unit, stderr, tracked, head, native_producers):
    src = Path(unit["source"])
    for manifest, cmd, raw in commands(stderr):
        if manifest != Path(unit["manifest"]) or "--crate-name " not in cmd:
            continue
        hit = re.search(r'--crate-name ([\w]+) --edition=\d+ ("[^"]+"|\S+) ', cmd)
        if not hit or (Path.cwd() / hit[2].strip('"')).resolve() != src:
            continue
        if unit["test"] != (" --test " in cmd):
            continue
        if unit["package"] == "slrusted" and unit["kind"] == "bin":
            require(f"SLRUSTED_GIT_COMMIT={head}&&" in raw, "build.rs emitted wrong commit")
        out = Path(re.search(r'--out-dir ("[^"]+"|\S+)', cmd)[1].strip('"'))
        extra = re.search(r"-C extra-filename=(-[0-9a-f]+)", cmd)
        require(extra and out.resolve().is_relative_to(TARGET), "unrecognized compiler output")
        dep = out / (hit[1] + extra[1] + ".d")
        text = dep.read_text(encoding="utf-8")
        inputs = text.splitlines()[0].split(": ", 1)[1].replace("\\ ", "\0").split()
        inputs = {(Path.cwd() / name.replace("\0", " ")).resolve() for name in inputs}
        require(src in inputs and inputs <= tracked.keys(), f"untracked or generated input in {dep}")
        if unit["package"] == "slrusted" and unit["kind"] == "bin":
            require(f"# env-dep:SLRUSTED_GIT_COMMIT={head}" in text, "missing commit in rustc dep-info")
        # A top-level cargo binary may be an alias of the hashed output under deps/.
        products = {Path(row.split(": ", 1)[0]) for row in text.splitlines() if ": " in row}
        require(any(p.resolve().is_relative_to(TARGET) and p.suffix in (".rlib", ".rmeta", ".exe", ".dll")
                    and sha(p) in unit["outputs"].values() for p in products), f"rustc output mismatch: {dep}")
        links = re.findall(r'--extern "?(\w+)=([^" ]+)"?', cmd)
        require(len(links) == cmd.count("--extern "), "unrecognized --extern path or alias")
        require(not re.search(r" (?:-l |-[CZ] link-|--sysroot|--remap-path-prefix|@)", cmd),
                "unsupported direct linker input")
        folders = re.findall(r'(?:^| )-L (?:native=(\S+)|"native=([^"]+)")', cmd)
        require(len(folders) == cmd.count("native="), "unrecognized native search path")
        for raw_folder in (plain or quoted for plain, quoted in folders):
            require(Path(raw_folder) in native_producers, f"unattributed native search path: {raw_folder}")
        return dict(dep_info=str(dep), dep_sha256=sha(dep), input_count=len(inputs),
                    native_paths=[plain or quoted for plain, quoted in folders],
                    command_sha256=hashlib.sha256(cmd.encode()).hexdigest(), externs=dict(links))
    raise ValueError(f"no matching compiler invocation: {src}")


def units(stdout, stderr, packages, tracked, head, prior, replay=False):
    artifacts, finished, external, native_events = [], False, set(), []
    for line in stdout.splitlines():
        if line.startswith('{"reason":'):
            obj = json.loads(line)
            if obj["reason"] == "build-finished":
                finished = obj["success"]
                break
            if obj["reason"] == "build-script-executed" and obj["package_id"].startswith("path+"):
                require(packages[obj["package_id"]]["name"] == "slrusted" and
                        not obj["linked_libs"] and not obj["linked_paths"] and
                        obj["env"] == [["SLRUSTED_GIT_COMMIT", head]] and
                        not any(Path(obj["out_dir"]).iterdir()), "unverified build.rs/OUT_DIR output")
            if obj["reason"] == "build-script-executed" and obj["linked_paths"]:
                native_events.append(obj)
            if obj["reason"] == "compiler-artifact":
                if obj["package_id"].startswith("path+"):
                    require(obj["package_id"] in packages, "path package outside selected workspace")
                    artifacts.append(obj)
                else:
                    external.update(Path(p) for p in obj["filenames"])
    require(finished and artifacts, "no completed workspace compilation")
    producers = {}
    if native_events:
        lock_path = Path.cwd() / "Cargo.lock"
        require(lock_path in tracked, "missing tracked Cargo.lock for native search paths")
        lock = tomllib.loads(lock_path.read_text(encoding="utf-8"))["package"]
        for obj in native_events:
            package = registry_package(obj["package_id"], lock)
            require(package, "native search path from unlocked package")
            for spec in obj["linked_paths"]:
                require(spec.startswith("native="), "unrecognized build-script linked path")
                path = Path(spec[len("native="):])
                require(path not in producers, "ambiguous native search path")
                producers[path] = (package, Path(obj["out_dir"]))
    result, was_fresh = [], []
    for obj in artifacts:
        pkg = packages[obj["package_id"]]
        target = obj["target"]
        require(obj["manifest_path"] == pkg["manifest_path"] and Path(target["src_path"]) in tracked,
                "untracked package or target")
        require(all(Path(f).resolve().is_relative_to(TARGET) for f in obj["filenames"]), "unexpected artifact")
        files = {path: sha(Path(path)) for path in obj["filenames"]
                 if Path(path).suffix in (".rlib", ".rmeta", ".exe", ".dll")}
        require(files, "missing compiled artifacts")
        unit = dict(package=pkg["name"], package_id=pkg["id"], manifest=obj["manifest_path"],
                    source=target["src_path"], name=target["name"], kind=target["kind"][0],
                    test=obj["profile"]["test"], executable=obj["executable"], outputs=files,
                    features=obj["features"], profile=obj["profile"])
        if obj["fresh"]:
            match = next((p for p in prior if all(p[k] == v for k, v in unit.items())), None)
            require(match, f"unattested Fresh output: {target['src_path']}; rerun without --reuse")
            trace = match["rustc"].copy()
            require(sha(Path(trace["dep_info"])) == trace["dep_sha256"], "dep-info changed")
        else:
            require(not replay, "unexpected rebuild between compile and run")
            trace = verify_invocation(unit, stderr, tracked, head, producers)
        unit["rustc"] = trace
        result.append(unit)
        was_fresh.append(obj["fresh"])
    names = {p["name"].replace("-", "_") for p in packages.values()}
    libs = {(u["name"], Path(f)): digest for u in result if not u["test"] for f, digest in u["outputs"].items()}
    third_party, native_cache = {}, {}
    for unit, fresh in zip(result, was_fresh, strict=True):
        trace = unit["rustc"]
        local, linked, native = {}, {}, {}
        for name, path in trace["externs"].items():
            if name in names:
                key = (name, Path(path))
                require(key in libs, f"foreign workspace --extern: {path}")
                local[name] = dict(path=path, sha256=libs[key])
            else:
                require(Path(path) in external and Path(path).resolve().is_relative_to(TARGET),
                        f"untracked extern: {path}")
                if path not in third_party:
                    third_party[path] = sha(Path(path))
                linked[path] = third_party[path]
        for folder in map(Path, trace["native_paths"]):
            require(folder in producers, f"unattributed native search path: {folder}")
            if folder not in native_cache:
                native_cache[folder] = native_files(folder, producers[folder])
            native.update(native_cache[folder])
        for kind, current in (("local_edges", local), ("third_party", linked), ("native", native)):
            require(not fresh or trace[kind] == current, f"Fresh artifact {kind} dependency changed: {unit['source']}")
            trace[kind] = current
    if replay:
        require(len(result) == len(prior) and all(u in result for u in prior), "artifact set changed")
    return result


def verify_test(stdout, stderr, built, exact):
    harnesses = [u for u in built if u["test"] and u["executable"]]
    require(len(harnesses) == 1, "expected exactly one libtest executable")
    unit = harnesses[0]
    exe = unit["executable"]
    require(exe in unit["outputs"], "unhashed executable")
    runs = [cmd for manifest, cmd, _ in commands(stderr)
            if manifest == Path(unit["manifest"]) and cmd.startswith(exe + " ")]
    require(len(runs) == 1 and runs[0].split()[1:] == exact, "did not run the expected test executable/args")
    selected = exact[exact.index("--exact") + 1:]
    require(sorted(re.findall(r"^test (\S+) \.\.\. ok\r?$", stdout, re.M)) == sorted(selected),
            "test name missing, extra, ignored or failed")
    counts = re.findall(r"^test result: ok\. (\d+) passed; 0 failed; 0 ignored;", stdout, re.M)
    require(counts == [str(len(selected))] and selected, "zero, partial or ambiguous result")
    require(not re.search(r"\b(?:skip|skipped|skipping)\b", stdout + "\n" + stderr, re.I),
            "possible fixture skip; inspect logs")
    return dict(executable=exe, sha256=unit["outputs"][exe], passed=selected)


def invoke(out, stage, args):
    preflight()
    process = subprocess.run(args, capture_output=True)
    for stream, data in (("stdout", process.stdout), ("stderr", process.stderr)):
        (out / f"{stage}.{stream}").write_bytes(data)
    require(process.returncode == 0, f"{stage} exit {process.returncode}; see {out}")
    return process.stdout.decode(), process.stderr.decode()


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--head", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--reuse", type=Path)
    parser.add_argument("--reuse-sha")
    parser.add_argument("--exact", action="append", required=True)
    parser.add_argument("--ignored", action="store_true")
    parser.add_argument("cargo", nargs=argparse.REMAINDER)
    opts = parser.parse_args()
    require(len(opts.exact) == len(set(opts.exact)) and
            all(re.fullmatch(r"[\w:]+", value) for value in opts.exact), "expected unique test names")
    opts.cargo = opts.cargo[1:] if opts.cargo[:1] == ["--"] else opts.cargo
    require(re.fullmatch(r"test -p [\w-]+ --(lib|(?:bin|test) [\w-]+)", " ".join(opts.cargo))
            and all(" " not in item for item in opts.cargo),
            "use: -- test -p package (--lib | --test target | --bin binary)")
    return opts


def main():
    opts = arguments()
    preflight()
    versions = environment()
    out = opts.out.resolve()
    require(out.parent == TARGET.parent, "choose a new receipt directory immediately beside target")
    out.mkdir()
    flags = ["--locked", "--offline", "--jobs", "2", "-vv", "--message-format=json-render-diagnostics"]
    base = ["cargo", *opts.cargo, *flags]
    args = ["--test-threads=1", "--show-output", *(["--ignored"] if opts.ignored else []),
            "--exact", *opts.exact]
    identity, tracked = snapshot(opts.head, versions)
    build = [*base, "--no-run"]
    run = [*base, "--", *args]
    identity["build"] = build
    prior = load_prior(opts.reuse, opts.reuse_sha, identity)
    packages, refresh = workspace(opts.cargo[2], (opts.cargo[3][2:], opts.cargo[-1]), tracked)
    if not prior:
        # Invalidation only; acceptance *requires* evidence of an actual rustc invocation below.
        for path in refresh:
            os.utime(path, None)
    prepared = units(*invoke(out, "compile", build), packages, tracked, opts.head, prior)
    require(snapshot(opts.head, versions)[1] == tracked, "workspace changed during compilation")
    stdout, stderr = invoke(out, "run", run)
    units(stdout, stderr, packages, tracked, opts.head, prepared, replay=True)
    test = verify_test(stdout, stderr, prepared, args)
    require(snapshot(opts.head, versions)[1] == tracked, "workspace changed while testing")
    proof = dict(status="TEST_RUN_PROVEN", identity=identity, units=prepared, run=run, test=test,
                 strict=True, data=str((Path.cwd() / "data").resolve()),
                 test_data=os.environ.get("SLRUSTED_TEST_DATA"), sl_managed=os.environ.get("SL_MANAGED"),
                 managed_provenance="NOT_VERIFIED", fixtures="NOT_VERIFIED", parent=opts.reuse_sha,
                 logs={p.name: sha(p) for p in out.iterdir()})
    file = out / "proof.json"
    file.write_text(json.dumps(proof, indent=2, sort_keys=True), encoding="utf-8")
    print(f"TEST_RUN_PROVEN: {len(opts.exact)} selected, {len(prepared)} workspace units")
    print(f"{file} SHA256={sha(file)}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, tarfile.TarError, subprocess.SubprocessError) as error:
        sys.exit(f"NOT PROVEN: {error}")
