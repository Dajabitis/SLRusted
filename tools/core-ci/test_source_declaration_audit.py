"""Synthetic controls for conservative source-only hints, never runtime admission."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("audit", Path(__file__).with_name("source_declaration_audit.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class SourceAuditTests(unittest.TestCase):
    def test_direct_and_conditional_test_attributes(self):
        text = ('// #[test]\nfn ordinary() {}\n#[test]\n#[ignore]\nfn ordinary_test() {}\n'
                '#[cfg_attr(feature = "x", test)]\nfn conditional() {}\n#[custom::test]\n'
                'async fn macro_hint() {}\n#[test]\nmacro_rules! unsupported {}\n')
        found, unmatched = audit.declarations(text)
        self.assertEqual([x["leaf"] for x in found], ["ordinary_test", "conditional", "macro_hint"])
        self.assertEqual(unmatched, [10])

    def test_multiline_cfg_attribute_is_a_source_hint_not_admission(self):
        found, unmatched = audit.declarations('#[test]\n#[cfg(all(\n    feature = "interop",\n    target_arch = "x86_64"\n))]\nfn conditional() {}\n')
        self.assertEqual(found, [{"leaf": "conditional", "attribute": "test", "line": 6}])
        self.assertEqual(unmatched, [])

    def test_platform_core_source_hint_counts_all_platforms_without_admission(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            path = "tests/ordinary.rs"
            (root / path).parent.mkdir()
            (root / path).write_text(
                "#[test]\nfn common() {}\n#[cfg(unix)]\n#[test]\nfn unix_case() {}\n",
                encoding="utf-8")
            row = {"package": "example", "name": "ordinary", "source": path, "kind": "test",
                   "core": ["common"], "requires_game_data": [],
                   "platform_core": {"linux": ["unix_case"]}}
            result = audit.audit_target(root, row, {path: "a" * 40}, {})
            self.assertEqual(result["catalog_selectors"], 2)
            self.assertEqual(result["unmatched_source_leaves"], [])
            self.assertEqual(result["catalog_selectors_without_direct_leaf_hint"], [])
            self.assertEqual(result["test_execution"], "NOT RUN")
            self.assertEqual(result["admission"], "NOT GRANTED")

    def test_target_scopes_and_ambiguous_leaf_hints(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d).resolve()
            files = {"src/lib.rs": '#[path = "../tests/shared.rs"]\nmod shared;\n#[test]\nfn known() {}\n',
                     "src/ordinary.rs": '#[test]\nfn known() {}\n#[test]\nfn new_name() {}\n',
                     "src/bin/tool.rs": '#[test]\nfn tool_case() {}\n',
                     "tests/shared.rs": '#[test]\nfn shared_case() {}\n',
                     "tests/other.rs": '#[test]\nfn unrelated() {}\n'}
            for path, text in files.items():
                file = root / path
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(text, encoding="utf-8")
            tracked = {p: "a" * 40 for p in files}
            lib = {"source": "src/lib.rs", "kind": "lib", "core": ["tests::known"], "requires_game_data": []}
            hint = audit.audit_target(root, lib, tracked, {})
            self.assertEqual(hint["source_files_scanned"], 3)
            self.assertEqual([x["leaf"] for x in hint["unmatched_source_leaves"]], ["new_name", "shared_case"])
            self.assertIn("known", hint["ambiguous_leaves"])
            self.assertEqual(hint["test_execution"], "NOT RUN")
            self.assertEqual(hint["admission"], "NOT GRANTED")
            bin_hint = audit.audit_target(root, lib | {"kind": "bin", "source": "src/bin/tool.rs", "core": []}, tracked, {})
            self.assertEqual([x["leaf"] for x in bin_hint["unmatched_source_leaves"]], ["tool_case"])
            test_hint = audit.audit_target(root, lib | {"kind": "test", "source": "tests/other.rs", "core": []}, tracked, {})
            self.assertEqual([x["leaf"] for x in test_hint["unmatched_source_leaves"]], ["unrelated"])


if __name__ == "__main__":
    unittest.main()
