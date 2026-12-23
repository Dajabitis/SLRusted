"""Synthetic fixtures only. Do not count as a stock run."""
import importlib.util
import pathlib
import struct
import unittest

spec=importlib.util.spec_from_file_location('envelope',pathlib.Path(__file__).with_name('authored_mirror_five.py'))
e=importlib.util.module_from_spec(spec); spec.loader.exec_module(e)
def ptr(f,p):
    return {'m_FileID':f,'m_PathID':p}
def base():
    return dict(m_GameObject=ptr(0,9),m_Enabled=1,m_Script=ptr(1,111),m_Name='',sceneId=0,
                _assetId=0,serverOnly=0,visible=0,hasSpawned=0)
class Tests(unittest.TestCase):
    def accept(self,tree):
        return e.envelope(tree,9,(1,111))
    def test_explicit_zeros_not_missing(self):
        actual=self.accept(base());self.assertEqual(actual,dict(authored_scene_id_hex='0000000000000000',
            authored_asset_id=0,authored_server_only=False,authored_visibility_raw=0,authored_enabled=True))
    def test_uint_width_not_platform_dependent(self):
        tree=base();tree.update(sceneId=2**64-1,_assetId=2**32-1)
        self.assertEqual(self.accept(tree)['authored_scene_id_hex'],'FFFFFFFFFFFFFFFF')
        for k,bad in [('sceneId',2**64),('_assetId',2**32),('_assetId',True),('serverOnly',2),('visible',1.0),('hasSpawned',17)]:
            with self.subTest(k=k,bad=bad),self.assertRaises(ValueError): self.accept(dict(base(),**{k:bad}))
    def test_synthetic_header_alignment_failure_rejected(self):
        # Native header: (owner f,p), enabled+3 padding, (script f,p).
        header=struct.pack('<iqB3xiq',0,9,1,1,111)
        self.assertEqual(struct.unpack_from('<iq',header,16),(1,111))
        bad=struct.unpack_from('<iq',header,13)
        self.assertNotEqual(bad,(1,111))
        with self.assertRaises(ValueError): self.accept(dict(base(),m_Script=ptr(*bad)))
    def test_actual_other_owner_rejected(self):
        for value in [ptr(0,8),ptr(1,9),ptr(0,True),{'m_FileID':0,'m_PathID':9,'other':True}]:
            with self.subTest(value=value),self.assertRaises(ValueError):self.accept(dict(base(),m_GameObject=value))
    def test_no_guessing_missing_or_extra_fields(self):
        for t in (dict(base(),other=3),{k:v for k,v in base().items() if k!='visible'}):
            with self.assertRaises(ValueError):self.accept(t)
    def test_changed_layout_cannot_be_read(self):
        e.check_layout(e.FIELDS)
        for t in (e.FIELDS[::-1],e.FIELDS[1:],e.FIELDS+(('int','other'),)):
            with self.assertRaises(ValueError):e.check_layout(t)
if __name__=='__main__':unittest.main()
