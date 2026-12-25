"""Stdlib-only tests for the SLForge CLI (tools/slforge-cli).

Run from the repository root:

    python -m unittest discover -s tools/slforge-cli/tests -v

These tests never execute dotnet, cargo, a game/server or plugin code.  They
only exercise Python code and are safe in a build-free window.
"""

from __future__ import annotations

import importlib.util
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
import warnings
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

# Importing the CLI as a module must not leave __pycache__ residue in the tree.
sys.dont_write_bytecode = True

CLI_PATH = Path(__file__).resolve().parents[1] / "slforge.py"
FIXTURES = Path(__file__).resolve().parent / "fixtures" / "templates"


def load_cli_module():
    spec = importlib.util.spec_from_file_location("slforge_cli_under_test", CLI_PATH)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    # dataclasses resolves annotations through sys.modules.
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


cli = load_cli_module()


def clean_env(*, empty_path: bool = False) -> dict[str, str]:
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    if empty_path:
        # Guarantee that no real dotnet invocation can be resolved.
        env["PATH"] = ""
        env.pop("DOTNET_ROOT", None)
    return env


def run_cli(args: list[str], cwd: str | Path, *, empty_path: bool = False) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, str(CLI_PATH), *args],
        cwd=str(cwd),
        env=clean_env(empty_path=empty_path),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=120,
    )


def run_json(args: list[str], cwd: str | Path, *, empty_path: bool = False) -> tuple[subprocess.CompletedProcess, dict]:
    completed = run_cli([*args, "--json"], cwd, empty_path=empty_path)
    try:
        data = json.loads(completed.stdout)
    except json.JSONDecodeError as exc:  # pragma: no cover - diagnostic aid
        raise AssertionError(f"Not JSON (exit {completed.returncode}):\nSTDOUT:\n{completed.stdout}\nSTDERR:\n{completed.stderr}") from exc
    return completed, data


BASE_MANIFEST = {
    "id": "example.hello",
    "entryAssembly": "HelloPlugin.dll",
    "entryType": "Example.Hello.HelloPlugin",
    "apiVersion": 2,
    "dependencies": [],
    "sharedAssemblies": [],
}


def manifest_bytes(manifest: dict | None = None, **overrides) -> bytes:
    data = dict(BASE_MANIFEST if manifest is None else manifest)
    data.update(overrides)
    return json.dumps(data).encode("utf-8")


def make_plugin_dir(root: Path, *, manifest: dict | None = None, files: dict[str, bytes] | None = None, with_entry: bool = True) -> Path:
    root.mkdir(parents=True, exist_ok=True)
    payload = {"plugin.json": manifest_bytes(manifest)}
    if with_entry:
        payload["HelloPlugin.dll"] = b"NOT A REAL PE FILE - the CLI must not load it"
    if files:
        payload.update(files)
    for name, data in payload.items():
        (root / name).write_bytes(data)
    return root


def make_zip(path: Path, entries: list[tuple[str, bytes, int | None]]):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", UserWarning)
        with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as zf:
            for name, data, mode in entries:
                info = zipfile.ZipInfo(name)
                info.compress_type = zipfile.ZIP_DEFLATED
                if mode is not None:
                    info.external_attr = mode << 16
                elif not name.endswith("/"):
                    info.external_attr = stat.S_IFREG | 0o644 << 16
                zf.writestr(info, data)


class ManifestTests(unittest.TestCase):
    def assertErrorCode(self, check, code: str):
        codes = [error["code"] for error in check.errors]
        self.assertIn(code, codes, f"expected {code}, got {codes}: {check.errors}")

    def test_valid_full_manifest(self):
        check = cli.validate_manifest_bytes(manifest_bytes())
        self.assertTrue(check.ok, check.errors)
        self.assertEqual(check.manifest["id"], "example.hello")
        self.assertEqual(check.manifest["dependencies"], [])

    def test_valid_minimal_manifest_omitting_optional_fields(self):
        data = {k: v for k, v in BASE_MANIFEST.items() if k not in ("dependencies", "sharedAssemblies")}
        check = cli.validate_manifest_bytes(json.dumps(data).encode())
        self.assertTrue(check.ok, check.errors)
        self.assertEqual(check.manifest["dependencies"], [])

    def test_null_dependency_arrays_are_treated_as_empty(self):
        check = cli.validate_manifest_bytes(manifest_bytes(dependencies=None, sharedAssemblies=None))
        self.assertTrue(check.ok, check.errors)
        self.assertEqual(check.manifest["dependencies"], [])
        self.assertEqual(check.manifest["sharedAssemblies"], [])

    def test_utf8_bom_is_accepted(self):
        check = cli.validate_manifest_bytes(b"\xef\xbb\xbf" + manifest_bytes())
        self.assertTrue(check.ok, check.errors)

    def test_case_insensitive_field_names_match_host(self):
        data = {
            "ID": "example.hello",
            "entryassembly": "HelloPlugin.dll",
            "EntryType": "Example.Hello.HelloPlugin",
            "APIVERSION": 2,
        }
        check = cli.validate_manifest_bytes(json.dumps(data).encode())
        self.assertTrue(check.ok, check.errors)

    def test_old_api_version_is_refused(self):
        check = cli.validate_manifest_bytes(manifest_bytes(apiVersion=1))
        self.assertFalse(check.ok)
        self.assertErrorCode(check, "MANIFEST_API_VERSION_UNSUPPORTED")

    def test_api_version_must_be_integer(self):
        for value in ("2", True, 2.0, None):
            with self.subTest(value=value):
                check = cli.validate_manifest_bytes(manifest_bytes(apiVersion=value))
                self.assertFalse(check.ok)
                self.assertErrorCode(check, "MANIFEST_INVALID_FIELD_TYPE")

    def test_unknown_manifest_field_is_refused(self):
        check = cli.validate_manifest_bytes(manifest_bytes(extraRuntimeFeature=True))
        self.assertFalse(check.ok)
        self.assertErrorCode(check, "MANIFEST_UNKNOWN_FIELD")

    def test_missing_required_fields_are_refused(self):
        for field in ("id", "entryAssembly", "entryType", "apiVersion"):
            with self.subTest(field=field):
                data = dict(BASE_MANIFEST)
                del data[field]
                check = cli.validate_manifest_bytes(json.dumps(data).encode())
                self.assertFalse(check.ok)
                self.assertErrorCode(check, "MANIFEST_MISSING_FIELD")

    def test_duplicate_fields_case_insensitive_are_refused(self):
        raw = b'{"id":"a","ID":"b","entryAssembly":"A.dll","entryType":"T","apiVersion":2}'
        check = cli.validate_manifest_bytes(raw)
        self.assertFalse(check.ok)
        self.assertErrorCode(check, "MANIFEST_INVALID_JSON")

    def test_invalid_json_and_non_object_are_refused(self):
        for raw in (b"{not json", b"[]", b"null", b"\xff\xfe", b""):
            with self.subTest(raw=raw[:8]):
                check = cli.validate_manifest_bytes(raw)
                self.assertFalse(check.ok)

    def test_manifest_size_limit(self):
        raw = manifest_bytes()
        padded = raw + b" " * (cli.MANIFEST_MAX_BYTES - len(raw) + 1)
        check = cli.validate_manifest_bytes(padded)
        self.assertFalse(check.ok)
        self.assertErrorCode(check, "MANIFEST_TOO_LARGE")

    def test_plugin_id_rules(self):
        invalid = ["", ".", "..", "a b", "a/b", "a\\b", "a\tb", "a\x00b", "x" * 129]
        for value in invalid:
            with self.subTest(value=value):
                check = cli.validate_manifest_bytes(manifest_bytes(id=value))
                self.assertFalse(check.ok)
                self.assertErrorCode(check, "MANIFEST_INVALID_ID")
        check = cli.validate_manifest_bytes(manifest_bytes(id=123))
        self.assertErrorCode(check, "MANIFEST_INVALID_FIELD_TYPE")
        ok = cli.validate_manifest_bytes(manifest_bytes(id="a" * 128))
        self.assertTrue(ok.ok, ok.errors)

    def test_entry_assembly_must_be_a_dll_leaf(self):
        for value in ("Plugins/Hello.dll", "Plugins\\Hello.dll", "C:Hello.dll", "Hello.exe", " ", "Hello.dll "):
            with self.subTest(value=value):
                check = cli.validate_manifest_bytes(manifest_bytes(entryAssembly=value))
                self.assertFalse(check.ok)
                self.assertErrorCode(check, "MANIFEST_INVALID_ENTRY_ASSEMBLY")

    def test_dependencies_rules(self):
        check = cli.validate_manifest_bytes(manifest_bytes(dependencies=["ok.dep", "ok.dep"]))
        self.assertErrorCode(check, "MANIFEST_DUPLICATE_DEPENDENCY")
        check = cli.validate_manifest_bytes(manifest_bytes(dependencies=["bad dep"]))
        self.assertErrorCode(check, "MANIFEST_INVALID_DEPENDENCY")
        check = cli.validate_manifest_bytes(manifest_bytes(dependencies=["example.hello"]))
        self.assertErrorCode(check, "MANIFEST_SELF_DEPENDENCY")
        check = cli.validate_manifest_bytes(manifest_bytes(dependencies=["ok.dep"]))
        self.assertTrue(check.ok, check.errors)

    def test_shared_assembly_rules(self):
        check = cli.validate_manifest_bytes(manifest_bytes(sharedAssemblies=["Lib.dll", "lib.dll"]))
        self.assertErrorCode(check, "MANIFEST_DUPLICATE_SHARED_ASSEMBLY")
        check = cli.validate_manifest_bytes(manifest_bytes(sharedAssemblies=["Sub/Lib.dll"]))
        self.assertErrorCode(check, "MANIFEST_INVALID_SHARED_ASSEMBLY")
        check = cli.validate_manifest_bytes(manifest_bytes(sharedAssemblies=["SLForge.SDK.dll"]))
        self.assertErrorCode(check, "MANIFEST_SHARED_SDK_RESERVED")
        check = cli.validate_manifest_bytes(manifest_bytes(sharedAssemblies=["Lib.dll"]))
        self.assertTrue(check.ok, check.errors)

    def test_invalid_dependency_element_type(self):
        check = cli.validate_manifest_bytes(manifest_bytes(dependencies=[123]))
        self.assertErrorCode(check, "MANIFEST_INVALID_FIELD_TYPE")


class PackagingSecurityTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="slforge-cli-test-"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_name_set_rejects_case_collision_and_duplicates(self):
        errors = cli.check_name_set(["Hello.dll", "hello.dll"])
        self.assertIn("ENTRY_CASE_COLLISION", [e["code"] for e in errors])
        errors = cli.check_name_set(["Hello.dll", "Hello.dll"])
        self.assertIn("ENTRY_DUPLICATE", [e["code"] for e in errors])

    def test_unsafe_names_are_flagged(self):
        cases = {
            "../evil.dll": "ENTRY_PATH_TRAVERSAL",
            "sub/../../evil.dll": "ENTRY_PATH_TRAVERSAL",
            "/abs/evil.dll": "ENTRY_ABSOLUTE_PATH",
            "C:/evil.dll": "ENTRY_DRIVE_OR_STREAM",
            "C:evil.dll": "ENTRY_DRIVE_OR_STREAM",
            "evil.dll\x00": "ENTRY_NUL",
            "con": "ENTRY_RESERVED_DEVICE_NAME",
            "evil.dll ": "ENTRY_TRAILING_DOT_OR_SPACE",
            "..": "ENTRY_PATH_TRAVERSAL",
            "sub/evil.dll": "ENTRY_NESTED_PATH",
        }
        for name, expected in cases.items():
            with self.subTest(name=name):
                problems = cli.archive_name_problems(name)
                self.assertIn(expected, problems, f"{name!r} -> {problems}")

    def test_plugin_dir_with_nested_or_missing_entry_is_rejected(self):
        root = make_plugin_dir(self.tmp / "nested", with_entry=False)
        (root / "sub").mkdir()
        (root / "sub" / "x.dll").write_bytes(b"x")
        check = cli.inspect_plugin_directory(root)
        codes = [e["code"] for e in check.errors]
        self.assertIn("ENTRY_NESTED_PATH", codes)
        self.assertIn("ENTRY_ASSEMBLY_MISSING", codes)

    def test_entry_assembly_case_mismatch_is_rejected(self):
        root = self.tmp / "case"
        root.mkdir()
        (root / "plugin.json").write_bytes(manifest_bytes())
        (root / "helloplugin.dll").write_bytes(b"x")
        check = cli.inspect_plugin_directory(root)
        self.assertIn("ENTRY_ASSEMBLY_CASE_MISMATCH", [e["code"] for e in check.errors])

    def test_directory_symlink_input_is_rejected(self):
        target = make_plugin_dir(self.tmp / "real")
        link = self.tmp / "link"
        try:
            os.symlink(target, link, target_is_directory=True)
        except (OSError, NotImplementedError):
            self.skipTest("symlinks unavailable on this host")
        check = cli.inspect_plugin_directory(link)
        self.assertIn("DIRECTORY_SYMLINK", [e["code"] for e in check.errors])

    def test_symlink_file_inside_directory_is_rejected(self):
        root = make_plugin_dir(self.tmp / "symlink-file")
        outside = self.tmp / "outside.dll"
        outside.write_bytes(b"x")
        try:
            os.symlink(outside, root / "Link.dll")
        except (OSError, NotImplementedError):
            self.skipTest("symlinks unavailable on this host")
        check = cli.inspect_plugin_directory(root)
        self.assertIn("ENTRY_SYMLINK", [e["code"] for e in check.errors])

    def test_hardlink_file_inside_directory_is_rejected(self):
        root = make_plugin_dir(self.tmp / "hardlink-file")
        source = root / "HelloPlugin.dll"
        link = root / "Hard.dll"
        try:
            os.link(source, link)
        except (OSError, NotImplementedError, AttributeError):
            self.skipTest("hardlinks unavailable on this host")
        check = cli.inspect_plugin_directory(root)
        self.assertIn("ENTRY_HARDLINK", [e["code"] for e in check.errors])
        completed, data = run_json(["pack", str(root), "--out", str(self.tmp / "hard.sfpkg")], self.tmp)
        self.assertEqual(completed.returncode, 1)
        self.assertFalse(data["ok"])
        self.assertFalse((self.tmp / "hard.sfpkg").exists())

    def test_pack_refuses_bad_directories(self):
        cases = []
        cases.append(make_plugin_dir(self.tmp / "no-entry", with_entry=False))
        root = make_plugin_dir(self.tmp / "subdir")
        (root / "sub").mkdir()
        cases.append(root)
        for root in cases:
            with self.subTest(root=root.name):
                completed, data = run_json(["pack", str(root), "--out", str(self.tmp / f"{root.name}.sfpkg")], self.tmp)
                self.assertEqual(completed.returncode, 1)
                self.assertFalse(data["ok"])
                self.assertFalse((self.tmp / f"{root.name}.sfpkg").exists())

    def test_pack_refuses_output_inside_input_directory(self):
        root = make_plugin_dir(self.tmp / "inside")
        completed, data = run_json(["pack", str(root), "--out", str(root / "x.sfpkg")], self.tmp)
        self.assertEqual(completed.returncode, 1)
        self.assertFalse(data["ok"])

    def test_pack_requires_sfpkg_suffix(self):
        root = make_plugin_dir(self.tmp / "suffix")
        completed = run_cli(["pack", str(root), "--out", str(self.tmp / "out.zip")], self.tmp)
        self.assertEqual(completed.returncode, 1)

    def test_archive_traversal_and_absolute_entries_are_rejected(self):
        payloads = {
            "traversal.sfpkg": [("plugin.json", manifest_bytes(), None), ("../evil.dll", b"x", None), ("HelloPlugin.dll", b"x", None)],
            "absolute.sfpkg": [("plugin.json", manifest_bytes(), None), ("/abs/evil.dll", b"x", None), ("HelloPlugin.dll", b"x", None)],
            "drive.sfpkg": [("plugin.json", manifest_bytes(), None), ("C:/evil.dll", b"x", None), ("HelloPlugin.dll", b"x", None)],
        }
        for name, entries in payloads.items():
            with self.subTest(name=name):
                archive = self.tmp / name
                make_zip(archive, entries)
                check, errors, _ = cli.inspect_sfpkg(archive)
                self.assertTrue(check.ok, check.errors)
                self.assertTrue(errors, "unsafe archive was not rejected")
                completed, data = run_json(["validate", str(archive)], self.tmp)
                self.assertEqual(completed.returncode, 1)
                self.assertFalse(data["ok"])

    def test_archive_case_collision_and_duplicate_are_rejected(self):
        archive = self.tmp / "case.sfpkg"
        make_zip(
            archive,
            [
                ("plugin.json", manifest_bytes(), None),
                ("HelloPlugin.dll", b"x", None),
                ("helloplugin.dll", b"y", None),
            ],
        )
        _, errors, _ = cli.inspect_sfpkg(archive)
        self.assertIn("ARCHIVE_CASE_COLLISION", [e["code"] for e in errors])

        archive = self.tmp / "dup.sfpkg"
        make_zip(
            archive,
            [
                ("plugin.json", manifest_bytes(), None),
                ("HelloPlugin.dll", b"x", None),
                ("HelloPlugin.dll", b"y", None),
            ],
        )
        _, errors, _ = cli.inspect_sfpkg(archive)
        self.assertIn("ARCHIVE_DUPLICATE", [e["code"] for e in errors])

    def test_archive_symlink_and_directory_entries_are_rejected(self):
        archive = self.tmp / "symlink.sfpkg"
        make_zip(
            archive,
            [
                ("plugin.json", manifest_bytes(), None),
                ("HelloPlugin.dll", b"x", None),
                ("Link.dll", b"target", 0o120777),
            ],
        )
        _, errors, _ = cli.inspect_sfpkg(archive)
        self.assertIn("ARCHIVE_SYMLINK_ENTRY", [e["code"] for e in errors])

        archive = self.tmp / "dir.sfpkg"
        make_zip(
            archive,
            [
                ("plugin.json", manifest_bytes(), None),
                ("HelloPlugin.dll", b"x", None),
                ("folder/", b"", None),
            ],
        )
        _, errors, _ = cli.inspect_sfpkg(archive)
        self.assertIn("ARCHIVE_DIRECTORY_ENTRY", [e["code"] for e in errors])

    def test_archive_with_invalid_manifest_is_invalid(self):
        archive = self.tmp / "badmanifest.sfpkg"
        make_zip(archive, [("plugin.json", manifest_bytes(apiVersion=1), None), ("HelloPlugin.dll", b"x", None)])
        completed, data = run_json(["validate", str(archive)], self.tmp)
        self.assertEqual(completed.returncode, 1)
        self.assertFalse(data["valid"])

    def test_pack_roundtrip_and_validate_archive(self):
        root = make_plugin_dir(self.tmp / "good", files={"README.md": b"# hello\n"})
        archive = self.tmp / "good.sfpkg"
        completed, data = run_json(["pack", str(root), "--out", str(archive)], self.tmp)
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertTrue(data["ok"])
        self.assertEqual(data["archiveSha256"], cli._sha256_hex(archive.read_bytes()))
        names = sorted(i["name"] for i in data["entries"])
        self.assertEqual(names, ["HelloPlugin.dll", "README.md", "plugin.json"])
        completed, validated = run_json(["validate", str(archive)], self.tmp)
        self.assertEqual(completed.returncode, 0, validated)
        self.assertTrue(validated["valid"])


class DeterministicArchiveTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="slforge-cli-det-"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_same_payload_produces_identical_archive_bytes(self):
        payload_a = {"b.dll": b"beta", "plugin.json": manifest_bytes(), "a.md": b"alpha"}
        payload_b = {"a.md": b"alpha", "plugin.json": manifest_bytes(), "b.dll": b"beta"}
        one = self.tmp / "one.sfpkg"
        two = self.tmp / "two.sfpkg"
        sha_one = cli.build_sfpkg(payload_a, one)
        sha_two = cli.build_sfpkg(payload_b, two)
        self.assertEqual(sha_one, sha_two)
        self.assertEqual(one.read_bytes(), two.read_bytes())

    def test_archive_metadata_is_fixed_and_sorted(self):
        payload = {"z.dll": b"z", "plugin.json": manifest_bytes(), "a.dll": b"a"}
        archive = self.tmp / "meta.sfpkg"
        cli.build_sfpkg(payload, archive)
        with zipfile.ZipFile(archive) as zf:
            infos = zf.infolist()
            self.assertEqual([i.filename for i in infos], ["a.dll", "plugin.json", "z.dll"])
            for info in infos:
                self.assertEqual(info.date_time, (1980, 1, 1, 0, 0, 0))
                self.assertEqual(info.compress_type, zipfile.ZIP_DEFLATED)
                self.assertEqual(info.external_attr >> 16, 0o100644)
                self.assertEqual(info.create_system, 3)

    def test_cli_pack_is_deterministic_across_runs(self):
        root = make_plugin_dir(self.tmp / "plug", files={"README.md": b"readme\n"})
        first = self.tmp / "first.sfpkg"
        second = self.tmp / "second.sfpkg"
        one, data_one = run_json(["pack", str(root), "--out", str(first)], self.tmp)
        two, data_two = run_json(["pack", str(root), "--out", str(second)], self.tmp)
        self.assertEqual(one.returncode, 0, one.stderr)
        self.assertEqual(two.returncode, 0, two.stderr)
        self.assertEqual(first.read_bytes(), second.read_bytes())
        self.assertEqual(data_one["archiveSha256"], data_two["archiveSha256"])


class TemplateRenderingTests(unittest.TestCase):
    VALUES = {
        "PLUGIN_ID": "example.sample",
        "PLUGIN_NAME": "Example Sample",
        "ROOT_NAMESPACE": "Example.Sample",
        "ENTRY_TYPE": "ExampleSamplePlugin",
        "SDK_PROJECT": "../../slforge/SLForge.SDK/SLForge.SDK.csproj",
    }

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="slforge-cli-new-"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_render_substitutes_all_supported_placeholders(self):
        template = cli.load_template(FIXTURES, "hello-sample")
        rendered = cli.render_template(template.metadata, template.files, self.VALUES, "hello-sample")
        self.assertNotIn("template.json", rendered)
        self.assertIn("Plugin.cs", rendered)
        plugin_cs = rendered["Plugin.cs"].decode("utf-8")
        self.assertIn("namespace Example.Sample;", plugin_cs)
        self.assertIn("public sealed class ExampleSamplePlugin", plugin_cs)
        self.assertNotIn("{{", plugin_cs)
        manifest = json.loads(rendered["plugin.json"])
        self.assertEqual(manifest["entryType"], "Example.Sample.ExampleSamplePlugin")
        self.assertEqual(manifest["entryAssembly"], "ExampleSamplePlugin.dll")
        self.assertEqual(manifest["id"], "example.sample")
        self.assertEqual(manifest["apiVersion"], 2)
        self.assertIn("../../slforge/SLForge.SDK/SLForge.SDK.csproj", rendered["Plugin.csproj"].decode())

    def test_binary_files_are_copied_unchanged(self):
        template = cli.load_template(FIXTURES, "hello-sample")
        rendered = cli.render_template(template.metadata, template.files, self.VALUES, "hello-sample")
        self.assertEqual(rendered["blob.bin"], template.files["blob.bin"])

    def test_unknown_placeholder_is_rejected(self):
        with self.assertRaises(cli.CliError) as caught:
            cli.render_template_text("bad.txt", b"{{UNKNOWN_TOKEN}}", self.VALUES, template_id="x")
        self.assertIn("unsupported placeholder", str(caught.exception))

    def test_binary_file_with_placeholder_is_rejected(self):
        with self.assertRaises(cli.CliError):
            cli.render_template_text("bad.bin", b"\x00{{PLUGIN_ID}}", self.VALUES, template_id="x")

    def test_new_generates_expected_project(self):
        out = self.tmp / "out" / "sample"
        completed, data = run_json(
            [
                "new",
                "example.sample",
                "--template",
                "hello-sample",
                "--out",
                str(out),
                "--templates-root",
                str(FIXTURES),
            ],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertTrue(data["ok"])
        self.assertIn("plugin.json", data["files"])
        self.assertNotIn("template.json", data["files"])
        self.assertTrue((out / "Plugin.cs").is_file())
        self.assertFalse((out / "template.json").exists())
        manifest = json.loads((out / "plugin.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["id"], "example.sample")
        self.assertEqual(manifest["entryType"], "Example.Sample.ExampleSamplePlugin")
        self.assertEqual(manifest["entryAssembly"], "ExampleSamplePlugin.dll")
        # The SDK_PROJECT reference must resolve to a real project file.
        csproj = (out / "Plugin.csproj").read_text(encoding="utf-8")
        sdk_ref = data["values"]["SDK_PROJECT"]
        self.assertIn(sdk_ref, csproj)
        resolved_ref = Path(sdk_ref) if Path(sdk_ref).is_absolute() else (out / sdk_ref)
        self.assertEqual(resolved_ref.resolve(), cli.default_sdk_project().resolve())
        self.assertTrue(cli.default_sdk_project().is_file())

    def test_new_accepts_exported_sdk_assembly(self):
        sdk = self.tmp / "exported-sdk" / "SLForge.SDK.dll"
        sdk.parent.mkdir(parents=True)
        sdk.write_bytes(b"fake-sdk-assembly")
        out = self.tmp / "out" / "exported"
        completed, data = run_json(
            [
                "new",
                "example.exported",
                "--template",
                "hello-sample",
                "--out",
                str(out),
                "--sdk",
                str(sdk),
                "--templates-root",
                str(FIXTURES),
            ],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertTrue(data["ok"])
        csproj = (out / "Plugin.csproj").read_text(encoding="utf-8")
        self.assertIn('<Reference Include="SLForge.SDK">', csproj)
        hint = f"<HintPath>{data['values']['SDK_PROJECT']}</HintPath>"
        self.assertIn(hint, csproj)
        self.assertIn("<Private>false</Private>", csproj)
        self.assertNotIn(f'<ProjectReference Include="{data["values"]["SDK_PROJECT"]}" />', csproj)
        self.assertNotIn("{{SDK_PROJECT}}", csproj)

    def test_new_sdk_path_with_xml_metacharacters(self):
        for suffix in (".csproj", ".dll"):
            with self.subTest(suffix=suffix):
                sdk = self.tmp / "SDK & tools" / ("SLForge.SDK" + suffix)
                sdk.parent.mkdir(exist_ok=True)
                sdk.write_bytes(b"synthetic-sdk")
                out = self.tmp / ("projects" + suffix)
                completed, data = run_json(
                    ["new", "example.sample", "--template", "hello-sample", "--out", str(out),
                     "--sdk", str(sdk), "--templates-root", str(FIXTURES)], self.tmp,
                )
                self.assertEqual(completed.returncode, 0, completed.stderr)
                project = ET.parse(out / "Plugin.csproj")
                if suffix == ".csproj":
                    sdk_ref = project.find(".//ProjectReference").attrib["Include"]
                else:
                    sdk_ref = project.find(".//Reference/HintPath").text
                    self.assertEqual(project.find(".//Reference/Private").text, "false")
                self.assertEqual(sdk_ref, data["sdkProject"])
                self.assertEqual((out / sdk_ref).resolve(), sdk.resolve())

    def test_new_rejects_output_directory_symlink_and_symlinked_ancestor(self):
        real = self.tmp / "real"
        real.mkdir()
        link = self.tmp / "link"
        try:
            os.symlink(real, link, target_is_directory=True)
        except OSError:
            self.skipTest("symlinks unavailable on this host")
        for out in (link, link / "nested"):
            with self.subTest(out=out.name):
                completed, data = run_json(
                    ["new", "example.sample", "--template", "hello-sample", "--out", str(out),
                     "--templates-root", str(FIXTURES)], self.tmp,
                )
                self.assertEqual(completed.returncode, 1, data)
                self.assertIn("link", data["error"]["message"].lower())
                self.assertEqual(list(real.iterdir()), [])

    def test_new_force_rejects_hardlinked_file_before_writes(self):
        out = self.tmp / "out"
        out.mkdir()
        original = self.tmp / "outside.txt"
        original.write_bytes(b"outside sentinel")
        linked = out / "README.md"
        try:
            os.link(original, linked)
        except OSError:
            self.skipTest("hardlinks unavailable on this host")
        completed, data = run_json(
            ["new", "example.sample", "--template", "hello-sample", "--out", str(out),
             "--templates-root", str(FIXTURES), "--force"], self.tmp,
        )
        self.assertEqual(completed.returncode, 1, data)
        self.assertIn("hardlink", data["error"]["message"].lower())
        self.assertEqual(original.read_bytes(), b"outside sentinel")
        self.assertEqual(list(out.iterdir()), [linked])

    def test_new_derives_valid_csharp_names_for_numeric_id(self):
        out = self.tmp / "numeric"
        completed, data = run_json(
            ["new", "123.first", "--template", "hello-sample", "--out", str(out),
             "--templates-root", str(FIXTURES)], self.tmp,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        manifest = json.loads((out / "plugin.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["id"], "123.first")
        self.assertEqual(manifest["entryType"], "_123.First._123FirstPlugin")
        self.assertEqual(manifest["entryAssembly"], "_123FirstPlugin.dll")
        source = (out / "Plugin.cs").read_text(encoding="utf-8")
        self.assertIn("namespace _123.First;", source)
        self.assertIn("public sealed class _123FirstPlugin", source)
        self.assertEqual(data["values"]["ROOT_NAMESPACE"], "_123.First")

    def test_new_rejects_reserved_csharp_identifiers(self):
        for flag, value in (("--namespace", "Example.class"), ("--entry-type", "class")):
            with self.subTest(flag=flag):
                out = self.tmp / flag[2:]
                completed, data = run_json(
                    ["new", "example.sample", "--template", "hello-sample", "--out", str(out),
                     "--templates-root", str(FIXTURES), flag, value], self.tmp,
                )
                self.assertEqual(completed.returncode, 1, data)
                self.assertFalse(out.exists())

    def test_new_rejects_msbuild_special_reference_path_without_writes(self):
        for directory in ("SDK;other", "SDK%20", "SDK$(Property)", "SDK@(Item)"):
            for suffix in (".csproj", ".dll"):
                with self.subTest(directory=directory, suffix=suffix):
                    sdk = self.tmp / directory / ("SLForge.SDK" + suffix)
                    sdk.parent.mkdir(exist_ok=True)
                    sdk.write_bytes(b"synthetic-sdk")
                    out = self.tmp / (directory + suffix + "-project")
                    completed, data = run_json(
                        ["new", "example.sample", "--template", "hello-sample", "--out", str(out),
                         "--sdk", str(sdk), "--templates-root", str(FIXTURES)], self.tmp,
                    )
                    self.assertEqual(completed.returncode, 1, data)
                    self.assertIn("MSBuild", data["error"]["message"])
                    self.assertFalse(out.exists())

    def test_new_rejects_compiler_intrinsic_reserved_csharp_identifiers(self):
        for keyword in ("__arglist", "__makeref", "__reftype", "__refvalue"):
            for flag, value in (("--namespace", "Example." + keyword), ("--entry-type", keyword)):
                with self.subTest(keyword=keyword, flag=flag):
                    out = self.tmp / (keyword + flag[2:])
                    completed, data = run_json(
                        ["new", "example.sample", "--template", "hello-sample", "--out", str(out),
                         "--templates-root", str(FIXTURES), flag, value], self.tmp,
                    )
                    self.assertEqual(completed.returncode, 1, data)
                    self.assertFalse(out.exists())

    def test_new_is_deterministic_for_same_inputs(self):
        outputs = []
        for name in ("one", "two"):
            out = self.tmp / name / "sample"
            completed = run_cli(
                [
                    "new",
                    "example.sample",
                    "--template",
                    "hello-sample",
                    "--out",
                    str(out),
                    "--templates-root",
                    str(FIXTURES),
                ],
                self.tmp,
            )
            self.assertEqual(completed.returncode, 0, completed.stderr)
            files = {p.relative_to(out).as_posix(): p.read_bytes() for p in out.rglob("*") if p.is_file()}
            outputs.append(files)
        self.assertEqual(outputs[0], outputs[1])

    def test_user_plugin_name_is_csharp_string_escaped(self):
        out = self.tmp / "escape" / "sample"
        completed, data = run_json(
            [
                "new",
                "example.sample",
                "--template",
                "hello-sample",
                "--name",
                'Quoted "Name"\\with\ttab',
                "--out",
                str(out),
                "--templates-root",
                str(FIXTURES),
            ],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertEqual(data["values"]["PLUGIN_NAME"], 'Quoted \\"Name\\"\\\\with\\ttab')
        source = (out / "Plugin.cs").read_text(encoding="utf-8")
        self.assertIn('Name => "Quoted \\"Name\\"\\\\with\\ttab";', source)

    def test_proposed_template_requires_explicit_flag(self):
        out = self.tmp / "proposed"
        completed, data = run_json(
            ["new", "example.proposed", "--template", "proposed-sample", "--out", str(out), "--templates-root", str(FIXTURES)],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 1)
        self.assertFalse(data["ok"])
        self.assertIn("PROPOSED", data["error"]["message"])
        self.assertFalse(out.exists())

        completed, data = run_json(
            [
                "new",
                "example.proposed",
                "--template",
                "proposed-sample",
                "--out",
                str(out),
                "--templates-root",
                str(FIXTURES),
                "--allow-proposed",
            ],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertEqual(data["templateStatus"], "proposed")
        self.assertIn("PROPOSED", (out / "Plugin.cs").read_text(encoding="utf-8"))

    def test_unknown_template_and_bad_ids_are_refused(self):
        for args in (
            ["new", "example.nope", "--template", "does-not-exist", "--out", str(self.tmp / "nope"), "--templates-root", str(FIXTURES)],
            ["new", "bad id", "--template", "hello-sample", "--out", str(self.tmp / "bad"), "--templates-root", str(FIXTURES)],
            ["new", "../escape", "--template", "hello-sample", "--out", str(self.tmp / "escape"), "--templates-root", str(FIXTURES)],
        ):
            with self.subTest(args=args[:2]):
                completed = run_cli(args, self.tmp)
                self.assertNotEqual(completed.returncode, 0)

    def test_missing_sdk_is_a_clear_failure(self):
        out = self.tmp / "nosdk"
        completed, data = run_json(
            [
                "new",
                "example.sample",
                "--template",
                "hello-sample",
                "--out",
                str(out),
                "--sdk",
                str(self.tmp / "missing.csproj"),
                "--templates-root",
                str(FIXTURES),
            ],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 1)
        self.assertIn("--sdk", data["error"]["message"])
        self.assertFalse(out.exists())

    def test_non_empty_output_requires_force(self):
        out = self.tmp / "existing"
        out.mkdir()
        (out / "keep.txt").write_text("keep", encoding="utf-8")
        completed = run_cli(
            ["new", "example.sample", "--template", "hello-sample", "--out", str(out), "--templates-root", str(FIXTURES)],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 1)
        completed = run_cli(
            ["new", "example.sample", "--template", "hello-sample", "--out", str(out), "--templates-root", str(FIXTURES), "--force"],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertTrue((out / "keep.txt").is_file())
        self.assertTrue((out / "plugin.json").is_file())

    def test_invalid_rendered_manifest_does_not_leave_partial_output(self):
        template_root = self.tmp / "templates"
        tdir = template_root / "bad-manifest"
        tdir.mkdir(parents=True)
        (tdir / "template.json").write_text(
            json.dumps(
                {
                    "schemaVersion": 1,
                    "id": "bad-manifest",
                    "title": "Bad",
                    "description": "Bad manifest fixture.",
                    "category": "test",
                    "status": "ready",
                    "prompt": "Bad.",
                    "placeholders": ["PLUGIN_ID"],
                }
            ),
            encoding="utf-8",
        )
        (tdir / "plugin.json").write_bytes(manifest_bytes(apiVersion=1))
        (tdir / "Plugin.cs").write_text("// content", encoding="utf-8")
        out = self.tmp / "bad-output"
        completed, data = run_json(
            ["new", "example.bad", "--template", "bad-manifest", "--out", str(out), "--templates-root", str(template_root)],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 1)
        self.assertFalse(data["ok"])
        self.assertFalse(out.exists())

    def test_unknown_template_metadata_field_is_refused(self):
        template_root = self.tmp / "templates"
        tdir = template_root / "extra-field"
        tdir.mkdir(parents=True)
        (tdir / "template.json").write_text(
            json.dumps(
                {
                    "schemaVersion": 1,
                    "id": "extra-field",
                    "title": "Extra",
                    "description": "Fixture.",
                    "category": "test",
                    "status": "ready",
                    "prompt": "Fixture.",
                    "placeholders": [],
                    "unexpected": True,
                }
            ),
            encoding="utf-8",
        )
        (tdir / "plugin.json").write_bytes(manifest_bytes())
        completed = run_cli(
            ["new", "example.extra", "--template", "extra-field", "--out", str(self.tmp / "extra"), "--templates-root", str(template_root)],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 1)


class ShippedTemplateAnalyzerOptInTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="slforge-cli-analyzers-"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def assert_inert_analyzer_opt_in(self, text: str, sdk_include: str):
        root = ET.fromstring(text)
        properties = list(root.iter("SLForgeAnalyzersProject"))
        self.assertEqual(len(properties), 1)
        self.assertEqual(properties[0].get("Condition"), "'$(SLForgeAnalyzersProject)' == ''")
        self.assertEqual((properties[0].text or "").strip(), "")

        gated_groups = [
            group for group in root.findall("ItemGroup")
            if group.get("Condition") == "'$(SLForgeAnalyzersProject)' != ''"
        ]
        self.assertEqual(len(gated_groups), 1)
        analyzer_refs = gated_groups[0].findall("ProjectReference")
        self.assertEqual(len(analyzer_refs), 1)
        analyzer_ref = analyzer_refs[0]
        self.assertEqual(analyzer_ref.get("Include"), "$(SLForgeAnalyzersProject)")
        self.assertEqual(analyzer_ref.get("ReferenceOutputAssembly"), "false")
        self.assertEqual(analyzer_ref.get("OutputItemType"), "Analyzer")

        unconditional_refs = [
            ref
            for group in root.findall("ItemGroup")
            if group.get("Condition") in (None, "")
            for ref in group.findall("ProjectReference")
        ]
        self.assertEqual([ref.get("Include") for ref in unconditional_refs], [sdk_include])
        self.assertEqual(list(root.iter("PackageReference")), [])
        self.assertNotIn("SLForge.Analyzers.csproj", text)

    def test_every_shipped_template_declares_inert_analyzer_opt_in(self):
        template_dirs = sorted(path for path in cli.default_templates_root().iterdir() if path.is_dir())
        self.assertEqual(len(template_dirs), 9)
        for template_dir in template_dirs:
            with self.subTest(template=template_dir.name):
                csproj = (template_dir / "Plugin.csproj").read_text(encoding="utf-8")
                self.assert_inert_analyzer_opt_in(csproj, "{{SDK_PROJECT}}")

    def test_generation_keeps_analyzer_opt_in_inactive_by_default(self):
        template_dirs = sorted(path for path in cli.default_templates_root().iterdir() if path.is_dir())
        for template_dir in template_dirs:
            with self.subTest(template=template_dir.name):
                out = self.tmp / template_dir.name
                completed, data = run_json(
                    [
                        "new",
                        "analyzers." + template_dir.name,
                        "--template",
                        template_dir.name,
                        "--allow-proposed",
                        "--out",
                        str(out),
                    ],
                    self.tmp,
                )
                self.assertEqual(completed.returncode, 0, completed.stderr)
                self.assertNotIn("SLForgeAnalyzersProject", data["values"])
                csproj = (out / "Plugin.csproj").read_text(encoding="utf-8")
                self.assert_inert_analyzer_opt_in(csproj, data["values"]["SDK_PROJECT"])


class CommandSmokeTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="slforge-cli-smoke-"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_info_json(self):
        completed, data = run_json(["info"], self.tmp)
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertEqual(data["name"], "slforge")
        self.assertEqual(data["manifest"]["apiVersion"], 2)
        self.assertEqual(data["commands"], ["new", "build", "pack", "validate", "doctor", "info"])
        self.assertFalse(data["packaging"]["hostLoadsSfpkgDirectly"])
        self.assertIn("statically linked", data["rustPlugins"])

    def test_info_does_not_write(self):
        before = sorted(p.as_posix() for p in self.tmp.rglob("*"))
        completed = run_cli(["info"], self.tmp)
        self.assertEqual(completed.returncode, 0)
        after = sorted(p.as_posix() for p in self.tmp.rglob("*"))
        self.assertEqual(before, after)

    def test_doctor_json(self):
        completed, data = run_json(["doctor", "--templates-root", str(FIXTURES)], self.tmp)
        self.assertEqual(completed.returncode, 0, completed.stderr)
        self.assertTrue(data["ok"])
        self.assertEqual(data["write"], "read-only")
        ids = [check["id"] for check in data["checks"]]
        self.assertIn("templates", ids)
        self.assertIn("dotnet", ids)
        self.assertIn("assembly-loading", ids)

    def test_validate_manifest_only_and_full_directory(self):
        out = self.tmp / "plug"
        completed = run_cli(
            ["new", "example.sample", "--template", "hello-sample", "--out", str(out), "--templates-root", str(FIXTURES)],
            self.tmp,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)
        completed, data = run_json(["validate", str(out), "--manifest-only"], self.tmp)
        self.assertEqual(completed.returncode, 0, data)
        self.assertTrue(data["valid"])
        # Source project has no built DLL yet, so full payload validation fails.
        completed, data = run_json(["validate", str(out)], self.tmp)
        self.assertEqual(completed.returncode, 1)
        self.assertIn("ENTRY_ASSEMBLY_MISSING", [e["code"] for e in data["errors"]])
        # A non-PE placeholder DLL is accepted: the CLI never loads assemblies.
        (out / "ExampleSamplePlugin.dll").write_bytes(b"this is not a PE image")
        completed, data = run_json(["validate", str(out)], self.tmp)
        self.assertEqual(completed.returncode, 0, data)
        self.assertTrue(data["valid"])

    def test_validate_read_only(self):
        root = make_plugin_dir(self.tmp / "ro")
        before = {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob("*") if p.is_file()}
        completed, _ = run_json(["validate", str(root)], self.tmp)
        self.assertEqual(completed.returncode, 0)
        completed, _ = run_json(["validate", str(root / "plugin.json")], self.tmp)
        self.assertEqual(completed.returncode, 0)
        after = {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob("*") if p.is_file()}
        self.assertEqual(before, after)

    def test_validate_rejects_missing_target_and_unsupported_kind(self):
        completed = run_cli(["validate", str(self.tmp / "missing")], self.tmp)
        self.assertEqual(completed.returncode, 1)
        stray = self.tmp / "stray.txt"
        stray.write_text("x", encoding="utf-8")
        completed = run_cli(["validate", str(stray)], self.tmp)
        self.assertEqual(completed.returncode, 1)

    def test_build_reports_missing_dotnet_without_running(self):
        project = self.tmp / "proj"
        project.mkdir()
        (project / "Plugin.csproj").write_text("<Project Sdk=\"Microsoft.NET.Sdk\" />", encoding="utf-8")
        completed, data = run_json(["build", "--project", str(project), "--dry-run"], self.tmp, empty_path=True)
        self.assertEqual(completed.returncode, 3, data)
        self.assertFalse(data["dotnet"]["available"])
        self.assertFalse(data["executed"])
        self.assertIn("dotnet", json.dumps(data).lower())

        completed, data = run_json(["build", "--project", str(project)], self.tmp, empty_path=True)
        self.assertEqual(completed.returncode, 3, data)
        self.assertFalse(data["executed"])
        self.assertFalse(data["ok"])

    def test_build_rejects_missing_project(self):
        completed = run_cli(["build", "--project", str(self.tmp / "nope")], self.tmp)
        self.assertEqual(completed.returncode, 1)
        empty = self.tmp / "empty"
        empty.mkdir()
        completed = run_cli(["build", "--project", str(empty)], self.tmp)
        self.assertEqual(completed.returncode, 1)

    def test_usage_errors_exit_2(self):
        completed = run_cli([], self.tmp)
        self.assertEqual(completed.returncode, 2)
        completed = run_cli(["not-a-command"], self.tmp)
        self.assertEqual(completed.returncode, 2)
        completed = run_cli(["new", "example.x"], self.tmp)
        self.assertEqual(completed.returncode, 2)

    def test_human_output_is_nonempty_for_each_command(self):
        root = make_plugin_dir(self.tmp / "human")
        checks = [
            (["info"], 0),
            (["doctor", "--templates-root", str(FIXTURES)], 0),
            (["validate", str(root)], 0),
            (["pack", str(root), "--out", str(self.tmp / "human.sfpkg")], 0),
        ]
        for args, expected in checks:
            with self.subTest(cmd=args[0]):
                completed = run_cli(args, self.tmp)
                self.assertEqual(completed.returncode, expected, completed.stderr)
                self.assertTrue(completed.stdout.strip())


if __name__ == "__main__":
    unittest.main()
