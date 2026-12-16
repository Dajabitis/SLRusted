"""Network-free regressions. No Cargo invocation, project build or fixture files needed."""
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("proof", Path(__file__).with_name("cargo-proof.py"))
proof = importlib.util.module_from_spec(spec)
spec.loader.exec_module(proof)


class ProofTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        target = self.root / "shared"
        target.mkdir()
        self.addCleanup(setattr, proof, "TARGET", proof.TARGET)
        proof.TARGET = target
        self.manifest = self.root / "Cargo.toml"
        self.lib = self.root / "lib.rs"
        self.test = self.root / "sample.rs"
        self.lib.write_text("branch-B")
        self.test.write_text("assert B")
        self.tracked = {file: proof.sha(file) for file in (self.lib, self.test)}
        self.rlib = target / "libprobe-aaaa.rlib"
        self.exe = target / "sample-bbbb.exe"
        self.rlib.write_text("B")
        self.exe.write_text("test")
        self.package = {"id": "path+file:///fixture", "name": "probe", "manifest_path": str(self.manifest)}
        self.pkgid = self.package["id"]
        self.packages = {self.pkgid: self.package}
        self.events = []
        self.stderr = ""
        for name, kind, src, suffix, product in [
            ("probe", "lib", self.lib, "aaaa", self.rlib),
            ("sample", "test", self.test, "bbbb", self.exe),
        ]:
            test = kind == "test"
            self.events.append(dict(reason="compiler-artifact", package_id=self.pkgid,
                                    manifest_path=str(self.manifest), target=dict(name=name, kind=[kind],
                                    src_path=str(src)), features=[], profile=dict(test=test), fresh=False,
                                    executable=str(product) if test else None, filenames=[str(product)]))
            dep = target / f"{name}-{suffix}.d"
            dep.write_text(f"{dep}: {src}\n{product}: {src}\n")
            opts = f" --test --extern probe={self.rlib}" if test else ""
            self.stderr += (f" Running {chr(96)}set CARGO_MANIFEST_PATH={self.manifest}&& rustc.exe "
                            f"--crate-name {name} --edition=2024 {src} -C extra-filename=-{suffix} "
                            f"--out-dir {target}{opts}{chr(96)}\n")
        self.events.append(dict(reason="build-finished", success=True))
        self.verified = self.units()
        self.stdout = "test sample::works ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;"
        self.args = ["--exact", "sample::works"]
        self.run = f" Running {chr(96)}set CARGO_MANIFEST_PATH={self.manifest}&& {self.exe} --exact sample::works{chr(96)}"

    def units(self, prior=(), replay=False):
        stdout = "\n".join(json.dumps(obj) for obj in self.events)
        return proof.units(stdout, self.stderr, self.packages, self.tracked,
                           "a" * 40, prior, replay)

    def test_exact_fresh_reuse_and_executable(self):
        for event in self.events[:2]:
            event["fresh"] = True
        self.stderr = ""
        self.assertEqual(self.units(self.verified, replay=True), self.verified)
        result = proof.verify_test(self.stdout, self.run, self.verified, self.args)
        self.assertEqual(result["passed"], ["sample::works"])

    def test_foreign_fresh_library_even_with_correct_cargo_src_and_extern_path(self):
        # A rebuilt B test + Cargo's correct B manifest do not authenticate bytes at the shared path.
        self.events[0]["fresh"] = True
        self.stderr = self.stderr.splitlines()[-1]
        self.rlib.write_text("A")
        for prior in ((), self.verified):
            with self.assertRaisesRegex(ValueError, "unattested Fresh"):
                self.units(prior)

    def test_fresh_old_executable_with_current_rlib(self):
        self.events[1]["fresh"] = True
        self.exe.write_text("stale")
        with self.assertRaisesRegex(ValueError, "unattested Fresh"):
            self.units(self.verified)

    def test_foreign_extern_even_when_compiled(self):
        self.stderr = self.stderr.replace(str(self.rlib), str(self.root / "other.rlib"))
        with self.assertRaisesRegex(ValueError, "foreign workspace"):
            self.units()

    def test_untracked_generated_input(self):
        with (proof.TARGET / "probe-aaaa.d").open("w") as file:
            file.write(f"probe.d: {self.lib} out.rs\n")
        with self.assertRaisesRegex(ValueError, "untracked or generated"):
            self.units()

    def test_no_matching_rustc(self):
        self.stderr = self.stderr.replace("CARGO_MANIFEST_PATH=", "WRONG_ROOT=")
        with self.assertRaisesRegex(ValueError, "no matching compiler"):
            self.units()

    def test_dependency_closure_is_required_not_just_test_binary(self):
        self.events.pop(0)
        with self.assertRaisesRegex(ValueError, "foreign workspace --extern"):
            self.units()

    def test_rebuild_on_run_invalidates_previous_compilation(self):
        with self.assertRaisesRegex(ValueError, "unexpected rebuild"):
            self.units(self.verified, replay=True)

    def test_changed_profile_cannot_inherit_fresh_proof(self):
        self.events[0]["fresh"] = True
        self.events[0]["profile"] = dict(test=False, debuginfo=1)
        with self.assertRaisesRegex(ValueError, "unattested Fresh"):
            self.units(self.verified)

    def test_foreign_path_package(self):
        self.events[0]["package_id"] = "path+file:///other#probe"
        with self.assertRaisesRegex(ValueError, "outside selected workspace"):
            self.units()

    def test_local_generated_build_script_needs_its_own_attestation(self):
        self.events.insert(0, dict(reason="build-script-executed", package_id=self.pkgid))
        with self.assertRaisesRegex(ValueError, "unverified build.rs"):
            self.units()

    def test_fresh_parent_cannot_adopt_rebuilt_child_at_same_link_path(self):
        self.events[1]["fresh"] = True
        self.stderr = self.stderr.splitlines()[0]
        self.rlib.write_text("changed child bytes")
        with self.assertRaisesRegex(ValueError, "Fresh artifact local_edges dependency changed"):
            self.units(self.verified)

    def test_fresh_parent_reuse_allowed_only_if_recompiled_link_bytes_match(self):
        self.events[1]["fresh"] = True
        self.stderr = self.stderr.splitlines()[0]
        self.assertEqual(self.units(self.verified), self.verified)

    def test_transitive_a_to_b_to_a_cannot_hide_behind_unchanged_direct_library(self):
        leaf = self.root / "shared_core.rs"
        leaf.write_text("unchanged tracked shared core from A")
        self.tracked[leaf] = proof.sha(leaf)
        artifact = proof.TARGET / "libshared_core-cccc.rlib"
        artifact.write_bytes(b"compiled A core")
        leaf_dep = proof.TARGET / "shared_core-cccc.d"
        leaf_dep.write_text(f"{leaf_dep}: {leaf}\n{artifact}: {leaf}\n")
        leaf_manifest = self.root / "leaf.toml"
        leaf_id = "path+file:///fixture/shared_core"
        self.packages[leaf_id] = dict(id=leaf_id, name="shared_core", manifest_path=str(leaf_manifest))
        event = dict(reason="compiler-artifact", package_id=leaf_id, manifest_path=str(leaf_manifest),
                     target=dict(name="shared_core", kind=["lib"], src_path=str(leaf)), features=[],
                     profile=dict(test=False), fresh=False, executable=None, filenames=[str(artifact)])
        self.events.insert(0, event)
        lines = self.stderr.splitlines()
        leaf_rustc = (f" Running {chr(96)}set CARGO_MANIFEST_PATH={leaf_manifest}&& rustc.exe "
                      f"--crate-name shared_core --edition=2024 {leaf} -C extra-filename=-cccc "
                      f"--out-dir {proof.TARGET}{chr(96)}")
        lines[0] = lines[0][:-1] + f" --extern shared_core={artifact}" + chr(96)
        self.stderr = "\n".join([leaf_rustc, *lines])
        a_receipt = self.units()
        self.assertEqual(a_receipt[1]["rustc"]["local_edges"]["shared_core"]["sha256"], proof.sha(artifact))
        # The harness is newly compiled against the same A gameplay bytes, but another tree
        # put different core bytes through the very same path. A freshly built harness
        # and a matching gameplay file cannot certify the unchanged-core assumption.
        artifact.write_bytes(b"compiled B core")
        self.events[1]["fresh"] = True
        self.stderr = "\n".join([leaf_rustc, lines[1]])
        with self.assertRaisesRegex(ValueError, "Fresh artifact local_edges dependency changed.*lib.rs"):
            self.units(a_receipt)
        artifact.write_bytes(b"compiled A core")
        self.assertEqual(self.units(a_receipt), a_receipt)

    def test_unknown_native_search_path(self):
        line = self.stderr.splitlines()[0]
        self.stderr = self.stderr.replace(line, line[:-1] + f" -L native={self.root}" + chr(96))
        with self.assertRaisesRegex(ValueError, "unattributed native search path"):
            self.units()

    def test_native_registry_bytes_must_match_exact_lock_and_archive_member(self):
        version = "0.52.6"
        name = "windows_x86_64_msvc"
        crate = f"{name}-{version}"
        index = "index.crates.io-1949cf8c6b5b557f"
        folder = self.root / "registry" / "src" / index / crate / "lib"
        folder.mkdir(parents=True)
        archive = self.root / "registry" / "cache" / index / (crate + ".crate")
        archive.parent.mkdir(parents=True)
        payload = b"sample import library"
        lib = folder / "windows.0.52.0.lib"
        lib.write_bytes(payload)
        with tarfile.open(archive, "w:gz") as tgz:
            member = tarfile.TarInfo(f"{crate}/lib/{lib.name}")
            member.size = len(payload)
            tgz.addfile(member, io.BytesIO(payload))
        package = dict(name=name, version=version, source=proof.REGISTRY, checksum=proof.sha(archive))
        self.assertEqual(proof.registry_package(f"{proof.REGISTRY}#{name}@{version}", [package]), package)
        self.assertIsNone(proof.registry_package("registry+https://example.invalid#fake@0.52.6", [package]))
        self.assertEqual(proof.registry_native(folder, package, self.root),
                         {str(lib): hashlib.sha256(payload).hexdigest()})
        lib.write_bytes(b"foreign")
        with self.assertRaisesRegex(ValueError, "library differs"):
            proof.registry_native(folder, package, self.root)
        archive.write_bytes(b"not the locked archive")
        with self.assertRaisesRegex(ValueError, "archive checksum"):
            proof.registry_native(folder, package, self.root)

    def test_known_prior_receipt_is_read_once(self):
        value = dict(status="TEST_RUN_PROVEN", identity={"root": "synthetic"}, units=self.verified)
        payload = json.dumps(value).encode()

        class Receipt:
            calls = 0

            def read_bytes(self):
                self.calls += 1
                return payload if self.calls == 1 else b"altered receipt"

        path = Receipt()
        self.assertEqual(proof.load_prior(path, hashlib.sha256(payload).hexdigest(), value["identity"]),
                         self.verified)
        self.assertEqual(path.calls, 1)

    def test_false_greens(self):
        for stdout, run in [("test result: ok. 0 passed; 0 failed; 0 ignored;", self.run),
                            (self.stdout + "\nskipping: missing fixture", self.run),
                            (self.stdout.replace("works", "obsolete"), self.run),
                            (self.stdout, self.run.replace(str(self.exe), "old.exe"))]:
            with self.assertRaises(ValueError):
                proof.verify_test(stdout, run, self.verified, self.args)

    def test_pinned_proof_identity(self):
        path = self.root / "proof.json"
        identity = dict(root="A", head="b" * 40, source_sha256="X", build=["test"])
        path.write_text(json.dumps(dict(identity=identity, units=self.verified, status="TEST_RUN_PROVEN")))
        digest = proof.sha(path)
        self.assertEqual(proof.load_prior(path, digest, identity), self.verified)
        for key in identity:
            with self.assertRaisesRegex(ValueError, "exact source"):
                proof.load_prior(path, digest, dict(identity, **{key: "changed"}))
        path.write_text(path.read_text() + " ")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            proof.load_prior(path, digest, identity)


if __name__ == "__main__":
    unittest.main()
