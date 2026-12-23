"""Validate a fresh, administrator-controlled native Linux run profile, then bind an exclusive audit log."""
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import sys

HEX=re.compile(r"[0-9a-f]{64}")
PORT_KEYS={"server_ip":"127.0.0.1","ipv4_bind_ip":"127.0.0.1","ipv6_bind_ip":"::1","online_mode":"false","forward_ports":"false","enable_query":"false","query_bind_ip1":"127.0.0.1","query_bind_ip2":"::1"}
LAB=b"dependency_paths:\n- $port\nplugin_paths:\n- $port\nload_unsupported_plugins: false\n"
BASE={"input.sha256","stock.sha256","stand-policy.json","supervise.py"}
def req(ok,msg):
    if not ok: raise ValueError(msg)
def rel(s):
    p=PurePosixPath(s)
    req(isinstance(s,str) and p.parts and not p.is_absolute() and p.as_posix()==s and
        all(a not in (".","..") and re.fullmatch(r"[a-zA-Z0-9 +_.()-]+",a) for a in p.parts),"unsafe path: "+repr(s))
    return s
def hashfile(path):
    h=hashlib.sha256()
    with path.open("rb") as f:
        for buf in iter(lambda:f.read(1024*1024),b""):h.update(buf)
    return h.hexdigest()
def scan(root):
    files=set();dirs=set()
    for current,ds,fs in os.walk(root,followlinks=False):
        for name in ds+fs:
            p=Path(current)/name;key=rel(p.relative_to(root).as_posix());st=p.lstat()
            if stat.S_ISDIR(st.st_mode):dirs.add(key)
            else:
                req(stat.S_ISREG(st.st_mode) and st.st_nlink==1,"refuse links/devices/multiple hard links: "+key)
                files.add(key)
    return files,dirs
def ledger(file):
    req(file.stat().st_size<=32*2**20,"ledger too large");result={};fold=set()
    for ln in file.read_text(encoding="utf-8").splitlines():
        m=re.fullmatch(r"([0-9a-f]{64})  (.+)",ln);req(m,"malformed hash row")
        key=rel(m[2]);req(key.casefold() not in fold,"duplicate row");fold.add(key.casefold());result[key]=m[1]
    return result
def strings(items, pattern):
    req(isinstance(items,list) and len(items)<=64 and all(isinstance(s,str) and re.fullmatch(pattern,s) for s in items),"invalid allowed file list")
    req(len(set(x.casefold() for x in items))==len(items),"duplicate allowed file")
    return set(items)
def owned_directory(p,private=False):
    st=p.lstat()
    req(stat.S_ISDIR(st.st_mode) and st.st_uid==0,"administrator-owned physical directory required")
    if private:req(stat.S_IMODE(st.st_mode)==0o700,"require root-owned 0700 native private profile")
    elif st.st_mode & 0o022:req((st.st_mode & stat.S_ISVTX) and st.st_uid==0,"untrusted parent, unless root sticky temp directory")
def validate(root,pin,mode,consent=None):
    req(os.geteuid()==0 and root.is_absolute() and root.resolve()==root,"root-owned absolute native path required")
    for p in root.parents:owned_directory(p)
    owned_directory(root,True)
    req(mode in ("preflight","launch","launch-approved-eula"),"unknown mode")
    files,dirs=scan(root)
    req(BASE <= files and HEX.fullmatch(pin) and hashfile(root/"input.sha256")==pin,"unreviewed inputs")
    d=ledger(root/"input.sha256")
    req("stand-policy.json" in d and hashfile(root/"stand-policy.json")==d["stand-policy.json"],"unreviewed closed policy")
    req((root/"stand-policy.json").stat().st_size<=65536,"policy too large")
    pol=json.loads((root/"stand-policy.json").read_bytes());req(set(pol)=={"port","plugins","deps","inputs"},"closed policy keys required")
    port=pol["port"];req(type(port) is int and 1024<=port<=65535,"port")
    plugins=strings(pol["plugins"],r"[A-Za-z0-9_.-]+[.]dll")
    deps=strings(pol["deps"],r"lib[A-Za-z0-9_+-]+[.]so(?:[.][0-9]+)*")
    extras=strings(pol["inputs"],r"[A-Za-z0-9_.-]+[.](?:tsv|csv|json)")
    h="home/.config/SCP Secret Laboratory/";lab=h+"LabAPI/";cfg=h+f"config/{port}/"
    cfgfiles={cfg+"config_"+n+".txt" for n in ("gameplay","sharing","remoteadmin")}
    cfgfiles.add(lab+f"LabApi-{port}.yml")
    expected=(BASE-{"input.sha256"})|cfgfiles|{lab+f"plugins/{port}/"+x for x in plugins}|{"deps/"+x for x in deps}|{"inputs/"+x for x in extras}
    req(set(d)==expected,"input.sha256 must exactly match approved controls, configs, plugins, deps and inputs")
    stock=ledger(root/"stock.sha256")
    req({"LocalAdmin","SCPSL.x86_64","UnityPlayer.so"}<=set(stock) and any(x.startswith("SCPSL_Data/Managed/") for x in stock),"stock must include original runtime")
    permission={"logs/preflight.log"} if mode!="preflight" else set()
    if mode=="launch-approved-eula":
        req(consent and HEX.fullmatch(consent) and "owner-consent.json" in files and hashfile(root/"owner-consent.json")==consent,"unreviewed opt-in receipt")
        expected.add("owner-consent.json")
    else:req(consent is None,"unexpected consent argument")
    all_expected=expected|{"input.sha256"}|{"payload/"+x for x in stock}
    req(files-permission==all_expected,"unexpected or missing file(s): "+repr(sorted((files-permission)^all_expected)[:8]))
    # Empty unexpected load directories are refused too. Only audited parents and a few explicit empty mount points.
    allowed_dirs={"payload","output","home","deps","inputs","logs",lab.rstrip("/")+"/plugins",lab+f"plugins/{port}"}
    for path in all_expected|permission:
        allowed_dirs.update(p.as_posix() for p in PurePosixPath(path).parents if p.parts)
    req(dirs<=allowed_dirs,"unknown directories: "+repr(sorted(dirs-allowed_dirs)[:8]))
    for x in ("payload","output","home","deps","inputs",lab+f"plugins/{port}"):req(x in dirs,"missing mount "+x)
    # A private 0700 parent excludes concurrent untrusted filesystem modification. All immutable controls also
    # require trusted ownership and no group/other write bits; runtime-writable HOME/payload are beneath root.
    for key in BASE|{"deps/"+n for n in deps}|{"inputs/"+n for n in extras}|({ "owner-consent.json"} if consent else set()):
        st=(root/key).lstat();req(st.st_uid==0 and not st.st_mode & 0o022,"untrusted control permissions: "+key)
    for key,sha in d.items():req(hashfile(root/key)==sha,"input changed: "+key)
    for key,sha in stock.items():req(hashfile(root/"payload"/key)==sha,"original payload changed: "+key)
    req((root/(lab+f"LabApi-{port}.yml")).read_bytes()==LAB,"LabAPI policy mismatch")
    vals={}
    for line in (root/(cfg+"config_gameplay.txt")).read_text(encoding="utf-8-sig").splitlines():
        k,sep,v=line.partition(":")
        if k.strip() in PORT_KEYS:req(k==k.strip() and k not in vals,"ambiguous config");vals[k]=v.strip()
    req(vals==PORT_KEYS,"loopback settings changed")
    for name in ("config_sharing","config_remoteadmin"):
        req((root/(cfg+name+".txt")).read_bytes()==(root/"payload/ConfigTemplates"/(name+".template.txt")).read_bytes(),"changed shipped template")
    return sorted(extras)
def main():
    root=Path(sys.argv[1]);pin=sys.argv[2];mode=sys.argv[3];consent=sys.argv[4] if len(sys.argv)==5 else None
    extras=validate(root,pin,mode,consent)
    # No post-open link resolution and no append. The log descriptor stays open through exec, outside
    # all mounts exposed to the child. Existing per-mode logs always reject rather than overwrite.
    rfd=os.open(root,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
    try:os.mkdir("logs",0o700,dir_fd=rfd)
    except FileExistsError:pass
    lfd=os.open("logs",os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW,dir_fd=rfd)
    st=os.fstat(lfd);req(st.st_uid==0 and stat.S_IMODE(st.st_mode)==0o700,"unsafe audit directory")
    name="preflight.log" if mode=="preflight" else "launch.log"
    log=os.open(name,os.O_CREAT|os.O_EXCL|os.O_WRONLY|os.O_NOFOLLOW,0o600,dir_fd=lfd)
    os.dup2(log,1);os.dup2(log,2)
    for fd in (log,lfd,rfd):os.close(fd)
    # Native Linux guest only, no environment from dotnet/Steam/WSL is propagated to the launcher.
    runner=str(Path(__file__).with_name("run-isolated.sh").resolve())
    args=["/usr/bin/unshare","--net","--pid","--mount","--fork","--mount-proc","/bin/bash",runner,"_inside",str(root),mode,consent or ""]
    os.execve(args[0],args,{"PATH":"/usr/sbin:/usr/bin:/sbin:/bin","LANG":"C.UTF-8"})
if __name__=="__main__":
    try:main()
    except (OSError,ValueError,TypeError,KeyError,IndexError) as err: print("Stock profile denied:",err,file=sys.stderr);sys.exit(2)
