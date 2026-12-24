#!/usr/bin/env python3
"""Regression tests for generated-contract newline handling.

Windows checkouts with core.autocrlf=true store generated contract files with
CRLF while generate_contracts.py emits LF. The --check gate must ignore line
ending differences but still reject real content drift.
"""
from __future__ import annotations

import hashlib
import importlib.util
import io
import json
import subprocess
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
GENERATOR = HERE.parent / "generate_contracts.py"
IDENTITY_GATE = HERE.parent / "contract_identity_gate.py"


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


def load_generator():
    return load_module("slforge_nextgen_generate_contracts", GENERATOR)


class GeneratedNewlineTests(unittest.TestCase):
    def setUp(self) -> None:
        self.gen = load_generator()

    def test_normalize_crlf_and_cr(self) -> None:
        self.assertEqual(self.gen.normalize_newlines("a\r\nb\rc\n"), "a\nb\nc\n")

    def test_crlf_checkout_is_not_stale(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = {"csharp": root / "Generated.cs", "rust": root / "generated.rs"}
            outputs = {
                "csharp": "class A {}\n// end\n",
                "rust": "pub fn a() {}\n// end\n",
            }
            for key, path in paths.items():
                path.write_bytes(outputs[key].replace("\n", "\r\n").encode("utf-8"))
            self.assertEqual(self.gen.stale_generated_outputs(outputs, paths), [])

    def test_real_drift_is_stale(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = {"csharp": root / "Generated.cs"}
            outputs = {"csharp": "class A {}\n"}
            paths["csharp"].write_bytes(b"class B {}\n")
            self.assertEqual(
                self.gen.stale_generated_outputs(outputs, paths),
                [str(paths["csharp"])],
            )

    def test_missing_file_is_stale(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            paths = {"csharp": Path(tmp) / "Generated.cs"}
            stale = self.gen.stale_generated_outputs({"csharp": "class A {}\n"}, paths)
            self.assertEqual(len(stale), 1)
            self.assertTrue(stale[0].endswith("Generated.cs (missing)"))


class FormattedRustIdentityTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        gen = load_generator()
        cls.gate = load_module("slforge_nextgen_identity_gate", IDENTITY_GATE)
        cls.compact = gen.render_rust_generated(gen.load_contract())
        cls.formatted = gen.format_rust(cls.compact)

    def test_rustfmt_preserves_every_descriptor_and_enum(self) -> None:
        # Includes multiline alias arrays, trailing commas, and the complete
        # ordered 682-descriptor catalog, not only a synthetic small case.
        self.assertNotEqual(self.compact, self.formatted)
        self.assertEqual(self.gate._rs_model(self.compact), self.gate._rs_model(self.formatted))

    def test_unconsumed_tokens_and_alias_syntax_are_rejected(self) -> None:
        start = self.formatted.index("pub static EVENTS:")
        marker = self.formatted.index("    EventDescriptor {", start)
        with self.assertRaisesRegex(self.gate.GateError, "unparseable text"):
            self.gate._rs_model(self.formatted[:marker] + "    UnexpectedToken,\n" + self.formatted[marker:])
        aliases = '"exiled:Player.DroppedItem",'
        self.assertIn(aliases, self.formatted)
        with self.assertRaisesRegex(self.gate.GateError, "unparseable text"):
            self.gate._rs_model(self.formatted.replace(aliases, aliases[:-1], 1))


class RawSourceProvenanceCheckoutTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.root = HERE.parents[2]
        manifest = json.loads((cls.root / "slforge/nextgen/contracts/events.v3.json").read_bytes())
        cls.sources = [manifest["provenance"][key] for key in ("catalog", "eventKind")]
        cls.paths = [source["vendoredPath"] for source in cls.sources]

    def test_explicit_checkout_representation_preserves_declared_raw_hashes(self) -> None:
        # Git's checkout conversion must produce the exact approved bytes even
        # with Linux-style LF defaults and Windows-style CRLF defaults.
        for autocrlf, eol in (("false", "lf"), ("input", "lf"), ("true", "crlf")):
            with tempfile.TemporaryDirectory() as tmp:
                prefix = Path(tmp).as_posix().rstrip("/") + "/"
                subprocess.run(
                    ["git", "-c", f"core.autocrlf={autocrlf}", "-c", f"core.eol={eol}",
                     "checkout-index", f"--prefix={prefix}", "--", *self.paths],
                    cwd=self.root, check=True,
                )
                for source in self.sources:
                    path = source["vendoredPath"]
                    with self.subTest(autocrlf=autocrlf, eol=eol, path=path):
                        checkout_bytes = (Path(tmp) / path).read_bytes()
                        self.assertEqual(hashlib.sha256(checkout_bytes).hexdigest(), source["sha256"])
                        self.assertEqual(hashlib.sha256((self.root / path).read_bytes()).hexdigest(), source["sha256"])

    def test_committed_git_archive_preserves_pinned_snapshot_bytes(self) -> None:
        # Read only the two selected member byte streams, without extraction.
        for autocrlf, eol in (("false", "lf"), ("input", "lf"), ("true", "crlf")):
            for fmt in ("zip", "tar"):
                raw = subprocess.check_output(
                    ["git", "-c", f"core.autocrlf={autocrlf}", "-c", f"core.eol={eol}",
                     "archive", f"--format={fmt}", "HEAD", "--", *self.paths],
                    cwd=self.root,
                )
                if fmt == "zip":
                    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
                        members = {path: archive.read(path) for path in self.paths}
                else:
                    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
                        members = {}
                        for path in self.paths:
                            member = archive.extractfile(path)
                            self.assertIsNotNone(member)
                            with member:
                                members[path] = member.read()
                for source in self.sources:
                    path = source["vendoredPath"]
                    with self.subTest(autocrlf=autocrlf, eol=eol, fmt=fmt, path=path):
                        self.assertEqual(hashlib.sha256(members[path]).hexdigest(), source["sha256"])


if __name__ == "__main__":
    unittest.main()
