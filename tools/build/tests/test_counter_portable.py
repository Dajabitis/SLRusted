"""Pure packaging Counter controls; never launch a compiler or exporter."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import slforge_build as build
import portable_managed as pm


# Independent literal from the native export.rs project template.
def exporter_project(sdk: Path) -> bytes:
    reference = str(sdk.resolve()).replace("&", "&amp;").replace('"', "&quot;").replace("<", "&lt;").replace(">", "&gt;")
    return ('<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net8.0</TargetFramework>'
            '<Nullable>enable</Nullable><ImplicitUsings>enable</ImplicitUsings>'
            '<AssemblyName>SLForge.Counter</AssemblyName></PropertyGroup><ItemGroup>'
            f'<ProjectReference Include="{reference}" /></ItemGroup></Project>').encode()


def generated(base: Path, sdk: Path) -> dict:
    source = base / "SLForge.Counter"
    source.mkdir(parents=True)
    project = source / "Generated.csproj"
    project.write_bytes(exporter_project(sdk))
    (source / "Generated.cs").write_bytes(b"namespace SLForge.Counter;\n")
    (source / "contract.json").write_bytes(b'{"namespace":"SLForge.Counter"}')
    stale = source / "obj/Release/net8.0/linux-x64"
    stale.mkdir(parents=True)
    (stale / "SLForge.Counter.dll").write_bytes(b"stale")
    return {"counter_project": project}


def fresh_snapshot(base: Path) -> Path:
    path = (base / "slforge/SLForge.SDK/SLForge.SDK.csproj")
    path.parent.mkdir(parents=True)
    path.write_text("fixture", encoding="utf-8")
    target = base / pm.TARGETS
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text("fixture", encoding="utf-8")
    return base.resolve()


class CounterPortableTests(unittest.TestCase):
    def test_exact_export_rebind_preserves_source_contract_and_freshness(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp).resolve()
            sdk = fresh_snapshot(base / "checkout") / "slforge/SLForge.SDK/SLForge.SDK.csproj"
            source = generated(base / "export", sdk)
            snap = fresh_snapshot(base / "snapshot")
            with patch.object(build, "SDK_PROJECT", sdk), patch.object(build, "GENERATED_DIR", base / "export"):
                receipt = build.admit_counter_export(source, snap)
            project = snap / pm.COUNTER_PROJECT
            self.assertIn(b'Include="../../slforge/SLForge.SDK/SLForge.SDK.csproj"', project.read_bytes())
            self.assertNotIn(str(sdk).encode(), project.read_bytes())
            self.assertEqual(set(p.name for p in project.parent.iterdir()), {"Generated.cs", "Generated.csproj", "contract.json"})
            for name in ("Generated.cs", "contract.json"):
                self.assertEqual((project.parent / name).read_bytes(), (source["counter_project"].parent / name).read_bytes())
            self.assertEqual(receipt, {name: hashlib.sha256((project.parent / name).read_bytes()).hexdigest() for name in receipt})
            self.assertEqual(len(receipt), 3)

    def test_refuses_unexpected_project_mutation_or_forbidden_input(self):
        for variant in ("project", "reference", "source", "contract", "rogue_source"):
            with self.subTest(variant=variant), tempfile.TemporaryDirectory() as tmp:
                base = Path(tmp).resolve()
                sdk = fresh_snapshot(base / "checkout") / "slforge/SLForge.SDK/SLForge.SDK.csproj"
                source = generated(base / "export", sdk)
                project = source["counter_project"]
                if variant == "project":
                    project.write_bytes(project.read_bytes().replace(b"</Project>", b"<Import Project='untrusted.targets' /></Project>"))
                elif variant == "reference":
                    project.write_bytes(exporter_project(base / "other/SLForge.SDK.csproj"))
                elif variant == "source":
                    (project.parent / "Generated.cs").write_bytes(b"a\r\n")
                elif variant == "contract":
                    (project.parent / "contract.json").write_bytes(b'{"namespace":"Other"}')
                else:
                    (project.parent / "Rogue.cs").write_bytes(b"not admitted")
                snap = fresh_snapshot(base / "snapshot")
                with patch.object(build, "SDK_PROJECT", sdk), patch.object(build, "GENERATED_DIR", base / "export"), self.assertRaises(build.BuildError):
                    build.admit_counter_export(source, snap)
                self.assertFalse((snap / pm.COUNTER_PROJECT).exists())

    def test_actual_portable_flags_are_scoped_to_exact_project(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp).resolve();snap = fresh_snapshot(base / "snapshot")
            project = snap / pm.COUNTER_PROJECT
            project.parent.mkdir(parents=True);project.write_text("fixture", encoding="utf-8")
            args = pm.portable_arguments(snap, pm.COUNTER_PROJECT, "a" * 40, base / "receipts")
            for arg in ("-p:Deterministic=true", "-p:DebugType=portable", "-p:UseSharedCompilation=false", f"-p:PathMap={snap}=/_/src", f"-p:SourceRevisionId={'a' * 40}", "-p:SLForgePortableBuild=true"):
                self.assertIn(arg, args)
            with self.assertRaises(pm.PortableBuildError):
                pm.portable_arguments(snap, "unrelated/Generated.csproj", "a" * 40, base / "bad-receipts")

    def test_clean_sdk_packaging_calls_only_qualified_counter_publish(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp).resolve(); staging=base/"staging";staging.mkdir(); commit="a"*40
            source=base/"export/SLForge.Counter/Generated.csproj"
            def snapshot(repo,dest,revision):
                project=dest/"slforge/SLForge.SDK/SLForge.SDK.csproj"
                project.parent.mkdir(parents=True);project.write_text("fixture",encoding="utf-8")
                output=project.parent/"bin/Release/net8.0";output.mkdir(parents=True)
                (output/"SLForge.SDK.dll").write_bytes(b"sdk")
                (output/"SLForge.SDK.xml").write_bytes(b"xml")
                return dest
            def run(args, **kwargs):
                self.assertEqual(args[:2],["dotnet","build"],"clean Counter must never publish original exporter project")
            with patch.object(build,"canonical_snapshot",side_effect=snapshot),patch.object(build,"portable_arguments",return_value=[]),patch.object(build,"portable_receipt",return_value={"policy":"fixture"}),patch.object(build,"canonical_text",return_value={}),patch.object(build,"run",side_effect=run),patch.object(build,"build_portable_counter",create=True,return_value={"qualified":True}) as counter,patch.object(build,"build_portable_analyzer",return_value={}):
                result=build.build_sdk_assets(staging,{"counter_project":source},"linux-x64",{},commit)
                counter.assert_called_once_with(staging,staging/"sdk",{"counter_project":source},"linux-x64",commit,{})
                self.assertEqual(result["counter_inputs"],{"qualified":True})

    def test_dirty_sdk_keeps_existing_unqualified_counter_path(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp).resolve(); staging=base/"staging";staging.mkdir()
            sdk=base/"checkout/SLForge.SDK/SLForge.SDK.csproj";sdk.parent.mkdir(parents=True);sdk.write_text("fixture",encoding="utf-8")
            analyzer=base/"checkout/SLForge.Analyzers/SLForge.Analyzers.csproj";analyzer.parent.mkdir(parents=True);analyzer.write_text("fixture",encoding="utf-8")
            original=generated(base/"export",sdk);calls=[]
            def run(args, **kwargs):
                calls.append(args)
                self.assertEqual(kwargs["env"],{"DIRTY":"fixture"})
                self.assertFalse(any(arg.startswith(("-p:PathMap=","-p:SLForgePortableBuild=","-p:SourceRevisionId=")) for arg in args))
                if args[2]==str(sdk):
                    directory=sdk.parent/"bin/Release/net8.0";directory.mkdir(parents=True)
                    (directory/"SLForge.SDK.dll").write_bytes(b"sdk");(directory/"SLForge.SDK.xml").write_bytes(b"xml")
                elif args[2]==str(analyzer):
                    directory=analyzer.parent/"bin/Release/netstandard2.0";directory.mkdir(parents=True)
                    (directory/"SLForge.Analyzers.dll").write_bytes(b"analyzer")
                else:
                    self.assertEqual(args[:3],["dotnet","publish",str(original["counter_project"])])
                    self.assertEqual(args[args.index("-r")+1],"linux-x64");self.assertEqual(args[args.index("--self-contained")+1],"false")
                    directory=Path(args[args.index("-o")+1]);directory.mkdir();(directory/"SLForge.Counter.dll").write_bytes(b"counter")
            with patch.object(build,"SDK_PROJECT",sdk),patch.object(build,"ANALYZER_PROJECT",analyzer),patch.object(build,"run",side_effect=run),patch.object(build,"build_portable_counter") as counter:
                self.assertIsNone(build.build_sdk_assets(staging,original,"linux-x64",{"DIRTY":"fixture"},None))
                counter.assert_not_called()
            self.assertEqual(len(calls),3);self.assertEqual((staging/"sdk/SLForge.Counter.dll").read_bytes(),b"counter")

    def test_final_publish_uses_fresh_project_and_attests_pdb(self):
        for mismatch in (False, True, "roster"):
            with self.subTest(mismatch=mismatch), tempfile.TemporaryDirectory() as tmp:
                base = Path(tmp).resolve(); sdk = fresh_snapshot(base / "checkout") / "slforge/SLForge.SDK/SLForge.SDK.csproj"
                source = generated(base / "export", sdk); staging=base / "staging";staging.mkdir(); sdk_dir=staging / "sdk";sdk_dir.mkdir()
                commit="a"*40;rid="linux-x64"
                def snapshot(repo, dest, revision):
                    self.assertEqual(revision, commit);return fresh_snapshot(dest)
                def run(args, *, env):
                    project=Path(args[2]);self.assertEqual(args[:2],["dotnet","publish"])
                    self.assertEqual(project.name,"Generated.csproj");self.assertNotEqual(project,source["counter_project"])
                    self.assertFalse((project.parent/"obj").exists());self.assertFalse((project.parent/"bin").exists())
                    self.assertEqual(args[args.index("-r")+1],rid);self.assertEqual(args[args.index("--self-contained")+1],"false")
                    self.assertIn("-p:Deterministic=true",args);self.assertIn("-p:DebugType=portable",args);self.assertIn(f"-p:SourceRevisionId={commit}",args);self.assertIn(f"-p:PathMap={project.parents[2]}=/_/src",args);self.assertEqual(env["DOTNET_CLI_UI_LANGUAGE"],"en-US")
                    output=Path(args[args.index("-o")+1]);output.mkdir()
                    for role in ("obj","bin"):
                        directory=project.parent/role/"Release/net8.0"/rid;directory.mkdir(parents=True)
                        for ext in ("dll","pdb"):
                            (directory/f"SLForge.Counter.{ext}").write_bytes(b"wrong" if mismatch is True and role=="obj" and ext=="pdb" else ext.encode())
                    for ext in ("dll","pdb"):(output/f"SLForge.Counter.{ext}").write_bytes(ext.encode())
                def receipt(repo,snap,revision,receipt_dir,project):
                    self.assertEqual(project,pm.COUNTER_PROJECT)
                    compile_rows=[{"path":"generated/SLForge.Counter/Generated.cs"}]
                    if mismatch=="roster":compile_rows.append({"path":"generated/SLForge.Counter/Rogue.cs"})
                    return {"generated":[],"compile":compile_rows}
                with patch.object(build,"SDK_PROJECT",sdk),patch.object(build,"GENERATED_DIR",base / "export"),patch.object(build,"canonical_snapshot",side_effect=snapshot),patch.object(build,"run",side_effect=run),patch.object(build,"portable_receipt",side_effect=receipt):
                    if mismatch:
                        reason="unexpected portable Counter compiler source roster" if mismatch=="roster" else "obj/bin/publish output mismatch"
                        with self.assertRaisesRegex(build.BuildError,reason):
                            build.build_portable_counter(staging,sdk_dir,source,rid,commit,{})
                        self.assertFalse((sdk_dir/"SLForge.Counter.dll").exists())
                    else:
                        result=build.build_portable_counter(staging,sdk_dir,source,rid,commit,{})
                        self.assertEqual(sorted(p.name for p in sdk_dir.iterdir()),["SLForge.Counter.dll"])
                        self.assertEqual(result["artifacts"]["SLForge.Counter.pdb"],{"sha256":hashlib.sha256(b"pdb").hexdigest(),"size":3,"staged":False})
                        self.assertEqual((sdk_dir/"SLForge.Counter.dll").read_bytes(),b"dll")

if __name__ == "__main__":
    unittest.main()
