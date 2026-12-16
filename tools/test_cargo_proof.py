"""Network-free regressions. No Cargo invocation, project build or fixture files needed."""
import importlib.util
import json
from pathlib import Path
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
        return proof.units(stdout, self.stderr, {self.pkgid: self.package}, self.tracked,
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
