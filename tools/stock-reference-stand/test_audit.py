"""Run in the privileged Linux test guest only. Fake payload files are inert text, never executed."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile
import unittest

import audit_profile as a
import prepare

@unittest.skipUnless(os.name=="posix" and os.geteuid()==0, "native test guest administrator required")
class ClosedProfile(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name);self.root.chmod(0o700)
        r=self.root;self.port=38621;self.lab=r/"home/.config/SCP Secret Laboratory/LabAPI"
        self.cfg=self.lab.parent/"config"/str(self.port);self.cfg.mkdir(parents=True)
        self.plugins=self.lab/"plugins"/str(self.port);self.plugins.mkdir(parents=True)
        for d in ("deps","inputs","output","payload/ConfigTemplates","payload/SCPSL_Data/Managed"):(r/d).mkdir(parents=True)
        stock=[]
        for n in ("LocalAdmin","SCPSL.x86_64","UnityPlayer.so","SCPSL_Data/Managed/text.dll","ConfigTemplates/config_sharing.template.txt","ConfigTemplates/config_remoteadmin.template.txt"):
            f=r/"payload"/n;f.write_bytes(b"SYNTHETIC, not executable");stock.append(n)
        priv=["stock.sha256","supervise.py","stand-policy.json"]
        for n in ("sharing","remoteadmin"):
            f=self.cfg/f"config_{n}.txt";shutil.copyfile(r/"payload/ConfigTemplates"/f"config_{n}.template.txt",f);priv.append(f.relative_to(r).as_posix())
        f=self.cfg/"config_gameplay.txt";f.write_text("".join(f"{k}: {v}\n" for k,v in a.PORT_KEYS.items()));priv.append(f.relative_to(r).as_posix())
        f=self.lab/f"LabApi-{self.port}.yml";f.write_bytes(a.LAB);priv.append(f.relative_to(r).as_posix())
        f=self.plugins/"Allowed.dll";f.write_bytes(b"synthetic text only");priv.append(f.relative_to(r).as_posix())
        (r/"deps/libtest.so.1").write_bytes(b"synthetic no ELF");priv.append("deps/libtest.so.1")
        (r/"inputs/plan.tsv").write_text("ok");priv.append("inputs/plan.tsv")
        (r/"stand-policy.json").write_text(json.dumps({"port":self.port,"plugins":["Allowed.dll"],"inputs":["plan.tsv"],"deps":["libtest.so.1"]}))
        (r/"stock.sha256").write_text("".join(f"{a.hashfile(r/'payload'/n)}  {n}\n" for n in stock))
        (r/"supervise.py").write_text("""
import os,socket,sys
from pathlib import Path
assert sys.argv[1:]==["preflight"]
assert os.geteuid()==65534 and os.getgroups()==[]
status=Path("/proc/self/status").read_text();assert "NoNewPrivs:\\t1" in status
for s in ("/init","/mnt/c","/run/WSL","/etc/shadow","/etc/resolv.conf","/instance/home","/instance/input.sha256","/instance/stock.sha256","/instance/owner-consent.json","/instance/logs"): assert not Path(s).exists(),s
assert Path("/instance/inputs/plan.tsv").read_text()=="ok"
for f,ip in ((socket.AF_INET,"127.0.0.1"),(socket.AF_INET6,"::1")):
    with socket.socket(f,socket.SOCK_DGRAM) as so:so.bind((ip,0))
print("closed synthetic namespace preflight confirmed")
""")
        (r/"input.sha256").write_text("".join(f"{a.hashfile(r/n)}  {n}\n" for n in priv));self.pin=a.hashfile(r/"input.sha256")
    def check(self):return a.validate(self.root,self.pin,"preflight")
    def invoke(self,mode="preflight"):
        return subprocess.run(["bash",str(Path(__file__).with_name("run-isolated.sh")),str(self.root),self.pin,mode],capture_output=True,timeout=25)
    def test_allowed(self):self.assertEqual(self.check(),["plan.tsv"])
    def test_rogue_files_rejected(self):
        for f in (self.plugins/"Rogue.dll",self.root/"deps/libnew.so.1",self.root/"payload/SCPSL_Data/Managed/unlisted.dll",self.root/"inputs/unreviewed.tsv"):
            with self.subTest(path=f):f.touch();self.assertRaises(ValueError,self.check);f.unlink()
    def test_links_rejected(self):
        for f in (self.plugins/"Rogue.dll",self.root/"deps/link",self.root/"inputs/link",self.root/"controller.log"):
            with self.subTest(path=f):f.symlink_to("/etc/passwd");self.assertRaises(ValueError,self.check);f.unlink()
        (self.root/"logs").symlink_to("/tmp",target_is_directory=True);self.assertRaises(ValueError,self.check)
    def test_hardlink_rejected(self):
        candidates=self.root/"inputs/fake.tsv";os.link(self.root/"inputs/plan.tsv",candidates);self.assertRaises(ValueError,self.check)
    def test_unsafe_control_permissions(self):
        (self.root/"supervise.py").chmod(0o666);self.assertRaises(ValueError,self.check)
    def test_private_root_required(self):
        self.root.chmod(0o755)
        try:self.assertRaises(ValueError,self.check)
        finally:self.root.chmod(0o700)
    def test_existing_log_never_appended(self):
        logs=self.root/"logs";logs.mkdir(mode=0o700);log=logs/"preflight.log";log.write_bytes(b"DO NOT TOUCH")
        self.assertNotEqual(self.invoke().returncode,0);self.assertEqual(log.read_bytes(),b"DO NOT TOUCH")
    def test_refuse_control_log_symlink_preserves_target(self):
        logs=self.root/"logs";logs.mkdir(mode=0o700)
        with tempfile.TemporaryDirectory() as d:
            target=Path(d)/"other";target.write_text("original");(logs/"preflight.log").symlink_to(target)
            self.assertNotEqual(self.invoke().returncode,0);self.assertEqual(target.read_text(),"original")
    def test_unauthorized_consent_mode(self):self.assertNotEqual(self.invoke("launch-approved-eula").returncode,0)
    def test_physical_preflight_and_unique_audit(self):
        res=self.invoke();self.assertEqual(res.returncode,0,(res.stderr,(self.root/"logs/preflight.log").read_bytes()))
        log=self.root/"logs/preflight.log";self.assertIn("closed synthetic namespace preflight confirmed",log.read_text())
        previous=log.read_bytes();self.assertNotEqual(self.invoke().returncode,0);self.assertEqual(log.read_bytes(),previous)
if __name__=="__main__":unittest.main()
