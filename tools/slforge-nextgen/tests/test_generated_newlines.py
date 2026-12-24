#!/usr/bin/env python3
"""Regression tests for generated-contract newline handling.

Windows checkouts with core.autocrlf=true store generated contract files with
CRLF while generate_contracts.py emits LF. The --check gate must ignore line
ending differences but still reject real content drift.
"""
from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
GENERATOR = HERE.parent / "generate_contracts.py"


def load_generator():
    spec = importlib.util.spec_from_file_location("slforge_nextgen_generate_contracts", GENERATOR)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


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


if __name__ == "__main__":
    unittest.main()
