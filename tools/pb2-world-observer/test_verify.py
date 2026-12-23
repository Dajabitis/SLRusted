"""Synthetic framing tests. Never produce a game capture."""
import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location("world_capture", pathlib.Path(__file__).with_name("verify.py"))
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
RUN = "00aabbcc-1111-2222-3333-444455556666"
HEAD = "\t".join(("pb2-public-world-v1", v.VERSION, "MapGenerated", RUN, v.MODULE, *v.MODULES))
ROW = "room\t-123\tLczClassDSpawn\tfixture\t3f800000\t00000000\tbf800000"
def sample(rows=(ROW,), totals="1\t0\t0\t0"):
    return ("\n".join((HEAD, v.COLUMNS, *rows, "totals\t"+totals))+"\n").encode()
class ObservationTests(unittest.TestCase):
    def bad(self, data):
        with self.assertRaises(ValueError):
            v.read_rows(data, RUN)
    def test_explicit_empty_other_registries(self):
        self.assertEqual(v.read_rows(sample(),RUN), {"room":1,"door":0,"locker":0,"generator":0})
    def test_duplicate_within_kind(self):
        self.bad(sample((ROW,ROW), "2\t0\t0\t0"))
    def test_cross_registry_id_not_global_asset_key(self):
        self.assertEqual(v.read_rows(sample((ROW,ROW.replace("room\t","door\t")), "1\t1\t0\t0"), RUN)["door"],1)
    def test_nonfinite_and_noncanonical(self):
        for value in (b"7fc00000", b"ff800000", b"1.0", b"BF800000"):
            with self.subTest(value=value): self.bad(sample().replace(b"3f800000",value))
    def test_truncation_or_forged_total(self):
        self.bad(sample()[:-1]); self.bad(sample(totals="1\t3\t0\t0")); self.bad(sample((), "0\t0\t0\t0"))
    def test_identity_phase_and_fields(self):
        for old,new in ((b"MapGenerated",b"RoundStarted"), (b"fixture",b"one\ttwo"), (b"fixture",b""), (v.MODULE.encode(),RUN.encode()),(RUN.encode(),v.MODULE.encode())):
            with self.subTest(old=old): self.bad(sample().replace(old,new))
    def test_completion_log_exact_line(self):
        marker = ("PB2 public world capture complete: " + RUN).encode("ascii")
        v.validate_marker(b"[INFO] " + marker + b"\r\n", RUN)
        for log in (marker+b"-different\n",marker+b"\n"+marker+b"\n",b"prefix"+marker,marker+b" "+marker, marker+b"-x\n"+marker+b"\n"):
            with self.subTest(log=log):
                with self.assertRaises(ValueError): v.validate_marker(log, RUN)
    def test_reject_unknown_registry(self):
        self.bad(sample().replace(b"room\t-123",b"player\t-123"))
if __name__ == "__main__": unittest.main()
