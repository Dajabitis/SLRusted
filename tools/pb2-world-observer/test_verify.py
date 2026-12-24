"""Synthetic framing tests. Never produce a game capture."""
import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location("world_capture", pathlib.Path(__file__).with_name("verify.py"))
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
RUN = "00aabbcc-1111-2222-3333-444455556666"
PROFILE = "linux"
_, MODULE, MODULES = v.PROFILES[PROFILE]
HEAD = "\t".join(("pb2-public-world-v2", v.VERSION, "MapGenerated", RUN, MODULE, *MODULES, PROFILE))
ROW = "room\t-123\tLczClassDSpawn\tfixture\t3f800000\t00000000\tbf800000\tno_public_identity\t-\t-\t-"
DOOR = ROW.replace("room\t","door\t").replace("no_public_identity\t-\t-\t-", "present\t0\t18446744073709551615\t123")
def sample(rows=(ROW,), totals="1\t0\t0\t0"):
    return ("\n".join((HEAD, v.COLUMNS, *rows, "totals\t"+totals))+"\n").encode()
class ObservationTests(unittest.TestCase):
    def bad(self, data):
        with self.assertRaises(ValueError):
            v.read_rows(data, RUN, PROFILE)
    def test_explicit_empty_other_registries(self):
        self.assertEqual(v.read_rows(sample(),RUN,PROFILE), {"room":1,"door":0,"locker":0,"generator":0})
    def test_duplicate_within_kind(self):
        self.bad(sample((ROW,ROW), "2\t0\t0\t0"))
    def test_cross_registry_id_not_global_asset_key(self):
        self.assertEqual(v.read_rows(sample((ROW,DOOR), "1\t1\t0\t0"), RUN, PROFILE)["door"],1)
    def test_nonfinite_and_noncanonical(self):
        for value in (b"7fc00000", b"ff800000", b"1.0", b"BF800000"):
            with self.subTest(value=value): self.bad(sample().replace(b"3f800000",value))
    def test_truncation_or_forged_total(self):
        self.bad(sample()[:-1]); self.bad(sample(totals="1\t3\t0\t0")); self.bad(sample((), "0\t0\t0\t0"))
    def test_identity_phase_and_fields(self):
        for old,new in ((b"MapGenerated",b"RoundStarted"), (b"fixture",b"one\ttwo"), (b"fixture",b""), (MODULE.encode(),RUN.encode()),(RUN.encode(),MODULE.encode())):
            with self.subTest(old=old): self.bad(sample().replace(old,new))
    def test_present_zero_vs_unavailable(self):
        for state in ("present\t0\t0\t0", "none_at_callback\t-\t-\t-"):
            row = DOOR[:DOOR.index("present")] + state
            self.assertEqual(v.read_rows(sample((ROW,row),"1\t1\t0\t0"),RUN,PROFILE)["door"],1)
    def test_reject_bad_id_width_or_state(self):
        good = sample((ROW,DOOR),"1\t1\t0\t0")
        for bad in (b"present\t4294967296\t0\t1",b"present\t1\t18446744073709551616\t1",b"present\t1\t0\t-1",b"none_at_callback\t0\t0\t0",b"present\t01\t0\t0"):
            self.bad(good.replace(b"present\t0\t18446744073709551615\t123",bad))
    def test_platform_mismatch_and_shared_network_identity(self):
        with self.assertRaises(ValueError): v.read_rows(sample(),RUN,"windows")
        self.assertEqual(v.read_rows(sample((ROW,DOOR,DOOR.replace("door\t-123","locker\t-124")), "1\t1\t1\t0"), RUN, PROFILE)["locker"],1)
    def test_completion_log_exact_line(self):
        marker = ("PB2 public world capture complete: " + RUN).encode("ascii")
        v.validate_marker(b"[INFO] " + marker + b"\r\n", RUN)
        for log in (marker+b"-different\n",marker+b"\n"+marker+b"\n",b"prefix"+marker,marker+b" "+marker, marker+b"-x\n"+marker+b"\n"):
            with self.subTest(log=log):
                with self.assertRaises(ValueError): v.validate_marker(log, RUN)
    def test_reject_unknown_registry(self):
        self.bad(sample().replace(b"room\t-123",b"player\t-123"))
    def test_ready_registry_partition(self):
        head="\t".join(("pb2-ready-world-v1",v.VERSION,"MapGenerated>WaitingForPlayers",RUN,v.READY[1],*MODULES,"linux"))
        records=[head,v.COLUMNS,ROW,v.EXCLUDED,"excluded\troom\t1\tvalid_scene_not_loaded\t77","excluded\tdoor\t0\tpublic_door_prefab\t-","totals\t2\t1\t0\t0"]
        def parse(lines):return v.read_rows(("\n".join(lines)+"\n").encode(),RUN,PROFILE,v.READY[1])
        out=parse(records);self.assertEqual(out["loaded"]["room"],1);self.assertEqual(out["registered"]["room"],2)
        for bad in ([*records[:-1],"totals\t3\t1\t0\t0"],[*records[:5],records[4],*records[5:]],
                    [*records[:4],records[4].replace("\t77","\t-"),*records[5:]], [records[0].replace(">WaitingForPlayers",""),*records[1:]]):
            with self.assertRaises(ValueError):parse(bad)
        only=[head,v.COLUMNS,v.EXCLUDED,"excluded\troom\t0\tinvalid_scene\t-","totals\t1\t0\t0\t0"]
        self.assertFalse(parse(only)["loaded_rooms_observed"])

if __name__ == "__main__": unittest.main()
