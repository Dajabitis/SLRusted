"""Synthetic-only source presence/absence semantics and log gate."""
import importlib.util
from pathlib import Path
import unittest
spec=importlib.util.spec_from_file_location("target8",Path(__file__).with_name("verify.py"));v=importlib.util.module_from_spec(spec);spec.loader.exec_module(v)
RUN="de48b00d-5006-421a-af54-01923b3de425"
KEYS={"fixture"+str(i) for i in range(8)}
HEAD="\t".join(("pb2-public-target8-v1",v.VERSION,"MapGenerated",RUN,v.LINUX_MVID,*v.MODULES,"linux",v.PLAN))
MISS="\t-\tno_matching_registered_room\t"+"\t".join(["-"]*9)
ROWS=[k+MISS for k in sorted(KEYS)]
def raw(rows):return ("\n".join([HEAD,v.COLUMNS,*rows,"totals\t8\t2\t"+str(len(rows))])+"\n").encode()
class Checks(unittest.TestCase):
    def invalid(self,rows):
        with self.assertRaises(ValueError):v.parse_rows(raw(rows),KEYS,RUN)
    def test_missing_is_not_absence(self):
        r=v.parse_rows(raw(ROWS),KEYS,RUN);self.assertEqual(r["sources_with_at_least_one_exact_path_match"],0)
    def test_actual_family_data(self):
        row="fixture0\t-121\tpresent\t-5\t0\t0\t0\t1\t1\t0\t0\t0"
        self.assertEqual(v.parse_rows(raw([row,*ROWS[1:]]),KEYS,RUN)["sources_with_at_least_one_exact_path_match"],1)
    def test_missing_target_and_extra_root_refused(self):
        self.invalid(ROWS[:-1]);self.invalid([*ROWS,ROWS[0]])
        self.invalid([*ROWS,ROWS[0].replace("\t-\tno_matching_registered_room","\t9\tmissing_segment")])
    def test_unknown_results_have_no_fields(self):
        self.invalid([ROWS[0][:-1]+"0",*ROWS[1:]])
    def test_ambiguous_path_valid_incomplete(self):
        row=ROWS[0].replace("\t-\tno_matching_registered_room","\t9\tambiguous_segment")
        self.assertEqual(v.parse_rows(raw([row,*ROWS[1:]]),KEYS,RUN)["row_counts_by_outcome"]["ambiguous_segment"],1)
    def test_sealed_plan_refusal(self):
        with self.assertRaises(ValueError):v.parse(raw(ROWS),b"fake\n",RUN)
    def test_log(self):
        mark=("PB2 exact world targets complete: "+RUN).encode()
        v.marker(b"[INFO] "+mark+b"\n",RUN)
        for log in (mark+b"-different",mark+b"\n"+mark):
            with self.assertRaises(ValueError):v.marker(log,RUN)
    def test_ready_subset_is_not_absence(self):
        head="\t".join(("pb2-ready-target8-v1",v.VERSION,"MapGenerated>WaitingForPlayers",RUN,v.READY_MVID,*v.MODULES,"linux",v.PLAN))
        rows=[x.replace("no_matching_registered_room","no_match_in_loaded_subset") for x in ROWS]
        def parse(rows,footer):
            return v.parse_rows(("\n".join([head,v.COLUMNS,*rows,footer])+"\n").encode(),KEYS,RUN)
        total="totals\t8\t2\t8\t0\t0\t0\t2"
        result=parse(rows,total);self.assertEqual(result["loaded_rooms"],0)
        self.assertEqual(result["excluded_rooms"]["valid_scene_not_loaded"],2)
        for badrows,badfoot in ((ROWS,total),(rows,total[:-1]+"1"),(rows,"totals\t8\t2\t8\t2\t0\t0\t0")):
            with self.assertRaises(ValueError):parse(badrows,badfoot)
        complete=[x.replace("no_match_in_loaded_subset","no_matching_loaded_registered_room") for x in rows]
        self.assertEqual(parse(complete,"totals\t8\t2\t8\t2\t0\t0\t0")["loaded_rooms"],2)

if __name__=="__main__": unittest.main()
