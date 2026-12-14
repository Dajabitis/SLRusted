r"""Materialize test-only overlays at the two fixed local Git commits.

Run python -I slforge/tests/prepare-damage-baselines.py D:\some-new-dir --include-head.
With --include-head, run this script at the committed candidate, not a dirty tree.
Does not check out branches, copy data, run any compiler or touch Cargo caches.
The runner consumes SLRUSTED_TEST_DATA pointing to the existing extracted data.
"""
import argparse
import hashlib
import io
from pathlib import Path
import re
import subprocess
import tarfile

SOURCE = Path(__file__).resolve().parents[2]
BASELINE = "f9b194649463672c1f4e0257ae09ef0fad53822c"
PUBLIC = "687b698a93c96c772881cfaeeeac6db1e46c2d5a"


def read(path):
    return (SOURCE / path).read_text(encoding="utf-8")


def extract(dst, sha):
    # No git metadata, ignored artifacts, private fixtures or binary caches.
    blob = subprocess.check_output([
        "git", "archive", "--format=tar", sha, "--", "Cargo.toml", "Cargo.lock",
        "rust-toolchain.toml", "crates", "tools/sl-bot", "tools/protocol-replay",
        "tools/oracle-normalize", "fuzz", "slforge",
    ], cwd=SOURCE)
    with tarfile.open(fileobj=io.BytesIO(blob)) as archive:
        for member in archive:
            if not member.isfile():
                continue
            path = (dst / member.name).resolve()
            if not path.is_relative_to(dst) or {"target", "obj"} & set(path.parts):
                raise ValueError(f"Unexpected source path {path}")
            if path.suffix not in {
                ".rs", ".toml", ".lock", ".md", ".cs", ".csproj", ".json",
                ".txt", ".props", ".targets",
            }:
                continue
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as out:
                out.write(archive.extractfile(member).read())
    print(sha, "source archive SHA256", hashlib.sha256(blob).hexdigest())


def overlay(dst, sha):
    def write(path, text):
        p = dst / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8", newline="\n")
        print(sha[:8], hashlib.sha256(p.read_bytes()).hexdigest(), path)

    for path in [
        "slforge/tests/FixturePlugin/DamageCostProbe.cs",
        "slforge/tests/SLForge.SDK.Tests/DamageMatrix.cs",
        "slforge/tests/measure-damage.ps1",
        "slforge/tests/SLForge.SDK.Tests/SLForge.SDK.Tests.csproj",
    ]:
        write(path, read(path))
    path = "slforge/tests/SLForge.SDK.Tests/Program.cs"
    hook = next(line for line in read(path).splitlines() if "SLFORGE_DAMAGE_MATRIX" in line)
    text = (dst / path).read_text(encoding="utf-8")
    marker = "    static int Main()\n    {"
    assert text.count(marker) == 1
    write(path, text.replace(marker, marker + "\n" + hook))
    path = "crates/sl-game/tests/custom_items.rs"
    text = (dst / path).read_text(encoding="utf-8")
    relative = 'Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")'
    assert text.count(relative) == 1
    text = text.replace(relative, 'Path::new(&std::env::var("SLRUSTED_TEST_DATA").unwrap()).to_path_buf()')
    if sha == BASELINE:
        text += '\n#[path = "custom_items/bench.rs"]\nmod bench;\n'
    write(path, text + '\n#[path = "custom_items/damage_matrix.rs"]\nmod damage_matrix;\n')
    path = "crates/sl-game/tests/custom_items/bench.rs"
    text = read(path)
    if sha == BASELINE:
        # ABI 21 predates the facade benchmark: share only the identical TLS allocator.
        text = ("use std::cell::Cell;\nuse std::alloc::{GlobalAlloc, Layout, System};\n"
                + text[text.index("thread_local!"):text.index("// dx-begin:rs-old")])
    write(path, text)
    path = "crates/sl-game/tests/custom_items/damage_matrix.rs"
    text = read(path)
    if sha == BASELINE:
        text = re.sub(r"(?ms)^ *// sdk22-begin.*?^ *// sdk22-end\n", "", text)
        assert "sdk22-" not in text and "sl_game::slforge_sdk" not in text
    write(path, text)
    (dst / "damage-source-sha.txt").write_text(sha, encoding="ascii")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("new_directory", type=Path)
    parser.add_argument("--include-head", action="store_true", help="Extract fixed candidate at clean HEAD too")
    options = parser.parse_args()
    root = options.new_directory.resolve()
    if options.include_head:
        if subprocess.check_output(["git", "status", "--porcelain"], cwd=SOURCE):
            raise SystemExit("Candidate must be a clean checkout before extraction")
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SOURCE, text=True).strip()
        if head in (BASELINE, PUBLIC):
            raise SystemExit("Use the committed candidate, not a baseline")
    if root.is_relative_to(SOURCE):
        raise SystemExit("Use a new directory outside the checkout")
    root.mkdir(exist_ok=False)
    for commit in (BASELINE, PUBLIC):
        directory = root / commit[:8]
        directory.mkdir()
        extract(directory, commit)
        overlay(directory, commit)
    if options.include_head:
        directory = root / "fixed"
        directory.mkdir()
        extract(directory, head)
        # HEAD already contains the probes, only provide the external fixture path.
        path = "crates/sl-game/tests/custom_items.rs"
        p = directory / path
        text = p.read_text(encoding="utf-8")
        relative = 'Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")'
        assert text.count(relative) == 1
        text = text.replace(relative, 'Path::new(&std::env::var("SLRUSTED_TEST_DATA").unwrap()).to_path_buf()')
        p.write_text(text, encoding="utf-8", newline="\n")
        (directory / "slforge/tests/measure-damage.ps1").write_text(
            read("slforge/tests/measure-damage.ps1"), encoding="utf-8", newline="\n")
        (directory / "damage-source-sha.txt").write_text(head, encoding="ascii")
