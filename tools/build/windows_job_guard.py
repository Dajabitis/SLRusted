"""Pure fail-closed job member identity decisions; no process control."""
from dataclasses import dataclass
import math

FORBIDDEN=frozenset({'cl.exe','link.exe','vctip.exe','lib.exe','rust-lld.exe','clang.exe','llvm-ar.exe','ld.lld.exe'}) # exact V7
# These V7 tool names require explicit exact image policy even if captured
# only by IOCP before the independent named snapshot can observe them.
REQUIRED_EXACT_IMAGES = frozenset({
    'clang-cl.exe', 'llvm-lib.exe', 'lld-link.exe', 'rustup.exe',
    'rustfmt.exe', 'cargo-fmt.exe',
})


def native_policy_missing(name, expected_images, exact_arguments):
    name = name.casefold()
    return ((name in REQUIRED_EXACT_IMAGES and name not in expected_images)
            or (name == 'rustup.exe' and name not in exact_arguments))

@dataclass(frozen=True)
class Binding:
    pid:int
    created:float
    name:str
    handle:object
    creation_filetime:int

class Ledger:
    def __init__(self,job,process,identity,signaled,gone_exceptions=(ProcessLookupError,), forbidden=FORBIDDEN):
        # job.bind(pid): only exact candidate from current job PID list, live
        # returned handle verified in that exact job and retained by job owner.
        self.job=job;self.process=process;self.identity=identity;self.signaled=signaled;self.known={};self.rejected=[];self.gone_exceptions=gone_exceptions;self.forbidden=FORBIDDEN|frozenset(x.casefold() for x in forbidden)
    def deny(self,pid,name,created,reason):
        row={'status':'REJECT','pid':pid,'name':name,'creation_time':created,'reason':reason};self.rejected.append(row);return row
    def admit(self,b,status,reason):return {'status':status,'pid':b.pid,'name':b.name,'creation_time':b.created,'creation_filetime':b.creation_filetime,'reason':reason}
    def process_matches(self,pid,name,created):
        p=self.process(pid)
        return p.pid==pid and p.create_time()==created and p.name().casefold()==name.casefold() and p.is_running()
    def classify(self,pid,name,created):
        if type(pid) is not int or pid<=0 or type(created) not in (int,float) or not math.isfinite(created) or created<=0 or not isinstance(name,str) or not name:
            return self.deny(pid,name,created,'incomplete named identity')
        if name.casefold() in self.forbidden:return self.deny(pid,name,created,'forbidden fallback, irrespective of job membership')
        prior=self.known.get(pid)
        if prior is not None:
            if prior.created!=created or prior.name.casefold()!=name.casefold():return self.deny(pid,name,created,'reused or changed named identity')
            try:
                expected={'pid':prior.pid,'creation_filetime':prior.creation_filetime}
                if self.identity(prior.handle)!=expected:return self.deny(pid,name,created,'retained process handle identity changed')
                # Handle remains open; it identifies the same kernel object even
                # after exit. A known signaled handle is exact prior membership
                # continuity, not an unknown-gone or numeric PID exemption.
                if self.signaled(prior.handle):return self.admit(prior,'CONFIRMED_OWNED_GONE','previously bound exact job-member handle signaled')
                if not self.job.member(prior.handle):return self.deny(pid,name,created,'live handle not in exact private job')
                try:matched=self.process_matches(pid,name,created)
                except self.gone_exceptions:
                    if self.identity(prior.handle)==expected and self.signaled(prior.handle):return self.admit(prior,'CONFIRMED_OWNED_GONE','previously bound exact job-member handle signaled during process disappearance')
                    return self.deny(pid,name,created,'known process disappeared without exact signaled handle')
                if not matched:
                    if self.identity(prior.handle)==expected and self.signaled(prior.handle):return self.admit(prior,'CONFIRMED_OWNED_GONE','previously bound exact job-member handle signaled during recheck')
                    return self.deny(pid,name,created,'live named sample identity changed')
                if self.identity(prior.handle)!=expected:return self.deny(pid,name,created,'retained process handle identity changed')
                if self.signaled(prior.handle):return self.admit(prior,'CONFIRMED_OWNED_GONE','previously bound exact job-member handle signaled during recheck')
                if not self.job.member(prior.handle):return self.deny(pid,name,created,'live handle not in exact private job')
                return self.admit(prior,'LIVE_OWNED','exact live retained member handle')
            except Exception:return self.deny(pid,name,created,'known exact handle/identity query unavailable')
        try:
            # Snapshot is the first identity. Immediately open a query-only
            # handle; no parent traversal or secondary PID-list snapshot first.
            # Retained handle stabilizes the kernel object. Exact current
            # process name/creation must match the original snapshot before
            # admission. Foreign pid is never assigned or terminated.
            h,raw=self.job.bind(pid)
            if raw.get('pid')!=pid or type(raw.get('creation_filetime')) is not int or raw['creation_filetime']<=0 or self.identity(h)!=raw:
                return self.deny(pid,name,created,'candidate handle creation differs')
            if self.signaled(h) or not self.job.member(h):return self.deny(pid,name,created,'unknown gone or not exact live job member')
            if not self.process_matches(pid,name,created) or self.identity(h)!=raw or self.signaled(h) or not self.job.member(h):
                return self.deny(pid,name,created,'unknown candidate changed/gone before exact binding')
            b=Binding(pid,created,name,h,raw['creation_filetime']);self.known[pid]=b
            return self.admit(b,'BOUND_LIVE_JOB_MEMBER','exact live handle and matching current snapshot; kernel membership verified')
        except Exception:return self.deny(pid,name,created,'unknown candidate or job membership unavailable')


def stage_disposition(root_exit,job_active,job_pids,all_retained_handles_signaled,ledger_rejections,global_named):
    # Call before cleanup; no success after a necessary cleanup or old failure.
    if ledger_rejections:return 'REJECT','unknown/reused/foreign/inaccessible/forbidden named identity'
    if root_exit!=0:return 'REJECT','root exit nonzero/unavailable'
    if job_active!=0 or job_pids or all_retained_handles_signaled is not True:return 'REJECT','owned job member survived parent exit or closure unknown'
    if global_named:return 'REJECT','foreign/unknown named process remains'
    return 'PASS','root exit0, exact job accounted empty and held handles signaled; separate outer resource/WSL/provenance checks still required'



def post_handles_closed(snapshot,fresh):
    # No later signaled state can waive a survivor actually captured in the
    # first post-parent-exit sample. Both captured and fresh exact holds matter.
    return snapshot['root_signaled'] is True and all(x is True for x in snapshot['member_handles_signaled']) and all(x is True for x in fresh)

def snapshot_held_roster_valid(snapshot,fresh):
    # The captured roster is immutable evidence. A late IOCP capture, even
    # already signaled, cannot supply a missing identity for an earlier list.
    captured={}
    for row in snapshot['held_roster']:
        pid=row['identity']['pid'];ft=row['identity']['creation_filetime']
        if type(pid) is not int or type(ft) is not int or pid<=0 or ft<=0 or row['signaled'] is not True:return False
        if pid in captured and captured[pid]!=ft:return False
        captured[pid]=ft
    if any(pid not in captured for pid in snapshot['pids']):return False
    current={}
    for row in fresh:
        pid=row['identity']['pid'];ft=row['identity']['creation_filetime']
        if row['signaled'] is not True or pid in current and current[pid]!=ft:return False
        current[pid]=ft
    return all(current.get(pid)==ft for pid,ft in captured.items())

def post_parent_live_observation(parent_signaled,same_root,candidate_signaled):
    return parent_signaled is True and same_root is False and candidate_signaled is False

def seed_prior_binding(ledger,prior_live,pid,name,created):
    # Only an entry produced by a successful exact live handle + FILETIME +
    # name + membership capture can seed. An unbound notification has no entry.
    b=prior_live.get(pid)
    if b is None:return None
    if b.get('post_parent_live') is True:return ledger.deny(pid,name,created,'exact prior live owned non-root observed after parent exit')
    if b.get('tool_violation') is True:return ledger.deny(pid,name,created,'prior live job handle failed exact native tool qualification')
    if b['created']!=created or b['name'].casefold()!=(name or '').casefold():return ledger.deny(pid,name,created,'named snapshot differs from prior exact job handle creation/name')
    prior=ledger.known.get(pid);seed=Binding(pid,created,name,b['handle'],b['raw']['creation_filetime'])
    if prior is not None and prior!=seed:return ledger.deny(pid,name,created,'named ledger differs from prior exact handle')
    ledger.known[pid]=seed;return None
