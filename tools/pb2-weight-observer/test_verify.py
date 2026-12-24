"""Synthetic readback tests only, with no stock process or observation claims."""
import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("verify", Path(__file__).with_name("verify.py"))
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
RUN = "3b28db0e-06dc-4096-b70b-18c6fce9f1fb"
MVID = "93584dd7-9023-408b-96f6-ecf25b7c1bc2"
MODEL = [{"item_id":str(i),"item_type_name":f"test{i}","prefab":f"fixture{i}","item_class":"Example.Item","local_model_f32_bits_hex":"3f800000"} for i in v.IDS]

def capture():
    header = "\t".join(("pb2-template-weights-v1",v.VERSION,"MapGenerated",RUN,MVID,v.GAME,v.API,v.VERSIONING))
    rows = [f"{i}\ttest{i}\tfixture{i}\tExample.Item\t3f800000" for i in v.IDS]
    return ("\n".join([header,v.COLUMNS]+rows)+"\n").encode()

class Contract(unittest.TestCase):
    def assert_invalid(self, raw):
        with self.assertRaises(ValueError):
            v.compare(raw,MODEL,RUN,MVID)
    def test_equal(self):
        self.assertEqual([],v.compare(capture(),MODEL,RUN,MVID))
    def test_valid_disagreement_is_preserved(self):
        differences=v.compare(capture().replace(b"3f800000",b"40000000",1),MODEL,RUN,MVID)
        self.assertEqual([(0,2.0)],[(d["item_id"],d["stock_kg"]) for d in differences])
    def test_reject_duplicate_and_missing(self):
        self.assert_invalid(capture().replace(b"\n1\ttest1",b"\n0\ttest0",1))
        self.assert_invalid(capture()[:capture().rfind(b"\n66\t")]+b"\n")
    def test_reject_extra_row(self):
        self.assert_invalid(capture()+b"0\ttest0\tfixture0\tExample.Item\t3f800000\n")
    def test_check_origin_members(self):
        for old,new in ((b"MapGenerated",b"InventoryList"),(v.GAME.encode(),v.API.encode()),(RUN.encode(),MVID.encode()),(MVID.encode(),RUN.encode()),(b"fixture0",b"instance0"),(b"Example.Item",b"Other.Item")):
            with self.subTest(old=old):
                self.assert_invalid(capture().replace(old,new,1))
    def test_invalid_floats(self):
        for bad in (b"7fc00000",b"ff800000",b"7f800000",b"bf800000",b"3f80",b"3F800000"):
            with self.subTest(bad=bad):
                self.assert_invalid(capture().replace(b"3f800000",bad,1))
    def test_bad_framing(self):
        self.assert_invalid(capture().replace(b"\n",b"\r\n"))
        self.assert_invalid(capture()[:-1])
    def test_model_pin(self):
        with self.assertRaises(ValueError):
            v.read_model(b"synthetic stand-in, not the reference file")

if __name__ == "__main__":
    unittest.main()
