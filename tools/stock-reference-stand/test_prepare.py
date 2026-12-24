import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import prepare as t

class ReferenceStand(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        base=Path(self.temp.name);self.source=base/"source";self.source.mkdir()
        cfg=self.source/"ConfigTemplates";cfg.mkdir()
        (cfg/"config_gameplay.template.txt").write_bytes(b"untouched: yes\r\n"+b"".join(k.encode()+b": default\r\n" for k in t.SETTINGS))
        for n in ("sharing","remoteadmin"):(cfg/f"config_{n}.template.txt").write_bytes(b"original\r\n")
        self.profile=base/"profile";self.manifest=base/"manifest.json"
        self.rows=[{"path":p.relative_to(self.source).as_posix(),"bytes":p.stat().st_size,"sha256":t.digest(p)} for p in cfg.iterdir()]
        self.manifest.write_text(json.dumps(self.rows));self.pin=t.digest(self.manifest)
    def m(self):return t.load_pinned_manifest(self.manifest,self.pin)
    def build(self):
        with patch("prepare.shutil.disk_usage",return_value=type("Space",(),{"free":51*2**30})()):
            t.prepare(self.source,self.profile,self.m(),38621,50)
    def test_isolated_copy_and_post(self):
        self.build();c=self.profile/"home"/".config"/"SCP Secret Laboratory"/"config"/"38621"
        self.assertIn(b"untouched: yes\r\n",(c/"config_gameplay.txt").read_bytes());self.assertEqual((c/"config_sharing.txt").read_bytes(),b"original\r\n")
        (self.profile/"payload"/"runtime.log").write_text("runtime")
        self.assertEqual(t.verify(self.profile/"payload",self.m(),True),["runtime.log"]);self.assertEqual(t.verify(self.source,self.m()),[])
    def test_modified_source_rejected_without_writing(self):
        (self.source/self.rows[0]["path"]).write_text("changed")
        with self.assertRaises(ValueError):self.build()
        self.assertFalse(self.profile.exists())
    def test_pin_mismatch(self):
        with self.assertRaises(ValueError):t.load_pinned_manifest(self.manifest,"f"*64)
    def test_unknown_files_rejected(self):
        (self.source/"extra").touch()
        with self.assertRaises(ValueError):t.verify(self.source,self.m())
    def test_traversal_duplicates_and_case(self):
        for suffix in ("../escape","A/../escape","/absolute","C:/secret","tmp/CON","s\\x"):
            with self.subTest(suffix=suffix), self.assertRaises(ValueError):t.safe_rel(suffix)
        self.rows.append(dict(self.rows[0],path=self.rows[0]["path"].upper()))
        self.manifest.write_text(json.dumps(self.rows))
        with self.assertRaises(ValueError):t.load_pinned_manifest(self.manifest,t.digest(self.manifest))
    def test_changed_template(self):
        for bad in (b"unrelated: yes\n", b"online_mode: false\nonline_mode: true\n"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):t.configure(bad)
    def test_existing_or_nested_destination(self):
        self.profile=self.source/"nested"
        with self.assertRaises(ValueError):self.build()
    def test_disk_reserve(self):
        with patch("prepare.shutil.disk_usage",return_value=type("Space",(),{"free":49*2**30})()):
            with self.assertRaises(ValueError):t.prepare(self.source,self.profile,self.m(),38621,50)
        self.assertFalse(self.profile.exists())
if __name__=="__main__":unittest.main()
