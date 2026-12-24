import importlib.util
from pathlib import Path
import unittest
spec=importlib.util.spec_from_file_location('reg',Path(__file__).with_name('room_registration_07.py'))
reg=importlib.util.module_from_spec(spec);spec.loader.exec_module(reg)
def room(n,limit,**kw):
    return {'identities':[None]*n,'max_amount':limit,'holiday_variants':[],**kw}
class Tests(unittest.TestCase):
    def test_registration_order_first_seen_and_instance_bounds(self):
        data={'rooms':{'a':room(3,2),'b':room(5,0),'c':room(4,99)},'generators':[
            {'kind':'atlas','compatible_rooms':['b','a','b']},{'kind':'single','room':'c'},{'kind':'single','room':'a'}]}
        self.assertEqual(reg.plan(data),{'b':(1,5,1),'a':(6,3,2),'c':(12,4,12)})
    def test_ordinary_registered_active_variant_only(self):
        data={'rooms':{'r':room(2,1,holiday_variants=[{'holiday':1,'room':'christmas'},{'holiday':0,'room':'ordinary'}]),
                       'ordinary':room(3,1),'christmas':room(4,1)},'generators':[{'kind':'single','room':'r'}]}
        self.assertEqual(reg.plan(data),{'ordinary':(1,3,1)})
    def test_no_unknown_generators(self):
        with self.assertRaises(ValueError):reg.plan({'rooms':{},'generators':[{'kind':'not_known'}]})
if __name__=='__main__':unittest.main()
