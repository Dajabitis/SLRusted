"""Small source/cohort and ancestry tests. No stock inputs."""
import importlib.util
from pathlib import Path
from types import SimpleNamespace as N
import unittest
spec=importlib.util.spec_from_file_location('room_envelopes',Path(__file__).with_name('authored_room_envelopes.py'))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)

def ptr(i,f=0):return N(m_FileID=f,m_PathID=i)
def obj(kind,value):return N(type=N(name=kind),read=lambda:value)
def graph():
    root=N(m_Name='Room',m_Component=[N(component=ptr(6))]);leaf=N(m_Name='Item',m_Component=[N(component=ptr(8))])
    src=N(objects={5:obj('GameObject',root),6:obj('Transform',N(m_Father=ptr(0),m_GameObject=ptr(5))),
                   7:obj('GameObject',leaf),8:obj('Transform',N(m_Father=ptr(6),m_GameObject=ptr(7)))})
    return src,leaf
class Cases(unittest.TestCase):
    def row(self,n='12',r='LCZ_372',p=None):return {'source_key':f'sharedassets2.assets:{n}','path':p or r+'/Item','root':r}
    def test_only_exact_nonseasonal_plan(self):
        rows=[self.row(),self.row('13','LCZ_372 Christmas'),self.row('14','HCZ_939 Halloween')]
        self.assertEqual(list(m.selection(rows)),[rows[0]['source_key']])
    def test_duplicate_invalid_id_and_misjoined_path_refused(self):
        for rows in ([self.row(),self.row()],[self.row('01')],[self.row('0')],[self.row(p='Other/Item')]):
            with self.subTest(rows=rows),self.assertRaises(ValueError):m.selection(rows)
    def test_exact_native_path(self):
        src,leaf=graph();self.assertEqual(m.ancestry(src,leaf,7),'Room/Item')
    def test_reject_cyclic_or_nonlocal_parent(self):
        for p in (ptr(8),ptr(6,1)):
            src,leaf=graph();src.objects[8].read().m_Father=p
            with self.subTest(p=p),self.assertRaises(ValueError):m.ancestry(src,leaf,7)
    def test_reject_wrong_native_owner_or_duplicate_transform(self):
        for mode in ('owner','duplicate'):
            src,leaf=graph()
            if mode=='owner':src.objects[8].read().m_GameObject=ptr(5)
            else:leaf.m_Component.append(N(component=ptr(8)))
            with self.subTest(mode=mode),self.assertRaises(ValueError):m.ancestry(src,leaf,7)
if __name__=='__main__':unittest.main()
