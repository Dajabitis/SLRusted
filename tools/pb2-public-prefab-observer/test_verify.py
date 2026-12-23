import importlib.util
from pathlib import Path
import unittest
spec=importlib.util.spec_from_file_location('prefab',Path(__file__).with_name('verify.py'));m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
RUN="de48b00d-5006-421a-af54-01923b3de425"
H="\t".join(("pb2-manager-prefabs-v1",m.VERSION,"MapGenerated>WaitingForPlayers",RUN,m.MVID,*m.MODULES,"linux"))
ONE="0\tordinary\tfixture\t13\tavailable\tdoor\t3";SKIP="1\tno_reviewed_ordinary_family\t-\t-\t-\t-\t-"
def parse(rows,tot):return m.parse(("\n".join([H,m.COLUMNS,*rows,"totals\t"+tot])+"\n").encode(),RUN)
class Tests(unittest.TestCase):
    def invalid(self,rows,tot="2\t1\t1"):
        with self.assertRaises(ValueError):parse(rows,tot)
    def test_empty_is_not_catalog(self):self.assertTrue(parse([],"0\t0\t0")["empty_manager_list"])
    def test_count_entries_not_rows(self):
        r=parse([ONE,ONE[:-1]+"4",SKIP],"2\t1\t1");self.assertEqual(r["reviewed_ordinary_entries"],1);self.assertEqual(r["known_public_array_slot_receipts"]["located"],2)
    def test_duplicate_slot_or_ambiguous_prefab(self):
        self.invalid([ONE,ONE,SKIP]);self.invalid([ONE,ONE.replace("fixture","other")[:-1]+"4",SKIP])
    def test_unavailable_and_zero(self):
        for state in ("available","not_initialized"):
            r=parse([ONE.replace("13\tavailable","0\t"+state)[:-1]+"-",SKIP],"2\t1\t1");self.assertEqual(r["zero_asset_id_entries"],1);self.assertEqual(r["known_public_array_slot_receipts"]["not_observed"],1)
        self.invalid([ONE.replace("available","not_initialized"),SKIP])
    def test_omissions_and_ordinals(self):
        self.invalid([ONE,SKIP.replace("\t-\t","\tprivate\t",1)]);self.invalid([ONE]);self.invalid([ONE,SKIP,SKIP])
    def test_overflow_labels(self):
        self.invalid([ONE.replace("\t13\t","\t4294967296\t"),SKIP]);self.invalid([ONE.replace("\tdoor\t","\tunknown\t"),SKIP])
    def test_strict_marker(self):
        s=("PB2 public manager prefab capture complete: "+RUN).encode()
        m.marker(b"[INFO] "+s+b"\n",RUN)
        for log in (s+b"-different",s+b"\n"+s,b"prefix"+s):
            with self.assertRaises(ValueError):m.marker(log,RUN)
if __name__=="__main__":unittest.main()
