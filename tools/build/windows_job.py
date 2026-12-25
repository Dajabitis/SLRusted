"""Opt-in Windows x64 build-stage containment, with an independent strict guard.

No launcher is called on import. The caller owns resource/exclusivity checks,
exact tool pins, evidence directory, and the decision to use this profile.
"""
from __future__ import annotations

from dataclasses import dataclass
import ctypes as C
import ctypes.wintypes as W
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import threading
import time
from typing import Callable, Mapping

import windows_job_guard as guard
from windows_job_iocp import Reader

if os.name == 'nt':
    import msvcrt
    K=C.WinDLL('kernel32',use_last_error=True);SIZE=C.c_size_t;HANDLE=W.HANDLE;DWORD=W.DWORD;BOOL=W.BOOL;VOID=C.c_void_p
    WAIT_OBJECT_0=0;WAIT_TIMEOUT=258;KILL_ON_JOB_CLOSE=0x2000;CREATE_FLAGS=0x4|0x400|0x80000|0x08000000 # suspended, Unicode env, EXTENDED_STARTUPINFO, no window; no breakaway
    JOB_LIST=0x2000d;HANDLE_LIST=0x20002;STARTF_USESTDHANDLES=0x100;QUERY_SYNC=0x1000|0x100000

    class BASIC(C.Structure):
        _fields_=[('PerProcessUserTimeLimit',C.c_int64),('PerJobUserTimeLimit',C.c_int64),('LimitFlags',DWORD),('MinimumWorkingSetSize',SIZE),('MaximumWorkingSetSize',SIZE),('ActiveProcessLimit',DWORD),('Affinity',SIZE),('PriorityClass',DWORD),('SchedulingClass',DWORD)]
    class IO(C.Structure):_fields_=[(n,C.c_uint64) for n in ('ReadOperationCount','WriteOperationCount','OtherOperationCount','ReadTransferCount','WriteTransferCount','OtherTransferCount')]
    class EXT(C.Structure):_fields_=[('BasicLimitInformation',BASIC),('IoInfo',IO),('ProcessMemoryLimit',SIZE),('JobMemoryLimit',SIZE),('PeakProcessMemoryUsed',SIZE),('PeakJobMemoryUsed',SIZE)]
    class ACCOUNT(C.Structure):_fields_=[(n,C.c_int64) for n in ('TotalUserTime','TotalKernelTime','ThisPeriodTotalUserTime','ThisPeriodTotalKernelTime')]+[(n,DWORD) for n in ('TotalPageFaultCount','TotalProcesses','ActiveProcesses','TotalTerminatedProcesses')]
    class START(C.Structure):
        _fields_=[('cb',DWORD),('lpReserved',W.LPWSTR),('lpDesktop',W.LPWSTR),('lpTitle',W.LPWSTR)]+[(n,DWORD) for n in ('dwX','dwY','dwXSize','dwYSize','dwXCountChars','dwYCountChars','dwFillAttribute','dwFlags')]+[('wShowWindow',W.WORD),('cbReserved2',W.WORD),('lpReserved2',C.POINTER(C.c_ubyte)),('hStdInput',HANDLE),('hStdOutput',HANDLE),('hStdError',HANDLE)]
    class STARTEX(C.Structure):_fields_=[('StartupInfo',START),('lpAttributeList',VOID)]
    class PI(C.Structure):_fields_=[('hProcess',HANDLE),('hThread',HANDLE),('dwProcessId',DWORD),('dwThreadId',DWORD)]

    def api(name,args,ret):
        f=getattr(K,name);f.argtypes=args;f.restype=ret;return f
    CreateJob=api('CreateJobObjectW',[VOID,W.LPCWSTR],HANDLE);SetJob=api('SetInformationJobObject',[HANDLE,C.c_int,VOID,DWORD],BOOL);QueryJob=api('QueryInformationJobObject',[HANDLE,C.c_int,VOID,DWORD,C.POINTER(DWORD)],BOOL);InJob=api('IsProcessInJob',[HANDLE,HANDLE,C.POINTER(BOOL)],BOOL);TerminateJob=api('TerminateJobObject',[HANDLE,W.UINT],BOOL)
    InitAttr=api('InitializeProcThreadAttributeList',[VOID,DWORD,DWORD,C.POINTER(SIZE)],BOOL);UpdateAttr=api('UpdateProcThreadAttribute',[VOID,DWORD,SIZE,VOID,SIZE,VOID,C.POINTER(SIZE)],BOOL);DeleteAttr=api('DeleteProcThreadAttributeList',[VOID],None)
    CreateProcess=api('CreateProcessW',[W.LPCWSTR,W.LPWSTR,VOID,VOID,BOOL,DWORD,VOID,W.LPCWSTR,C.POINTER(START),C.POINTER(PI)],BOOL);Resume=api('ResumeThread',[HANDLE],DWORD);Close=api('CloseHandle',[HANDLE],BOOL);Wait=api('WaitForSingleObject',[HANDLE,DWORD],DWORD);ExitCode=api('GetExitCodeProcess',[HANDLE,C.POINTER(DWORD)],BOOL);GetPid=api('GetProcessId',[HANDLE],DWORD);GetTimes=api('GetProcessTimes',[HANDLE,*([C.POINTER(W.FILETIME)]*4)],BOOL);Open=api('OpenProcess',[DWORD,BOOL,DWORD],HANDLE);Current=api('GetCurrentProcess',[],HANDLE);Dup=api('DuplicateHandle',[HANDLE,HANDLE,HANDLE,C.POINTER(HANDLE),DWORD,BOOL,DWORD],BOOL);TerminateProcess=api('TerminateProcess',[HANDLE,W.UINT],BOOL);GetHandleFlags=api('GetHandleInformation',[HANDLE,C.POINTER(DWORD)],BOOL)

    def need(ok,msg):
        if not ok:raise RuntimeError(msg)
    def win(ok,msg):
        if not ok:raise OSError(C.get_last_error(),msg)

    def identity(h):
        fields=[W.FILETIME() for _ in range(4)];win(GetTimes(h,*[C.byref(v) for v in fields]),'GetProcessTimes');pid=GetPid(h);win(pid,'GetProcessId');return {'pid':int(pid),'creation_filetime':(int(fields[0].dwHighDateTime)<<32)|int(fields[0].dwLowDateTime)}
    def signaled(h):
        v=Wait(h,0);need(v in (WAIT_OBJECT_0,WAIT_TIMEOUT),'process wait query failed');return v==WAIT_OBJECT_0
    def exit_code(h):
        need(signaled(h),'process has not exited');v=DWORD();win(ExitCode(h,C.byref(v)),'GetExitCodeProcess');return int(v.value)
    def wait_exit(h,secs):need(Wait(h,int(secs*1000))==WAIT_OBJECT_0,'owned process exit wait failed')

    class Job:
        def __init__(self):
            need((C.sizeof(START),C.sizeof(STARTEX),C.sizeof(PI),C.sizeof(BASIC),C.sizeof(EXT),C.sizeof(ACCOUNT))==(104,112,24,64,144,48),'unexpected x64 Win32 ABI')
            self.h=CreateJob(None,None);win(self.h,'CreateJobObjectW');self.root=None;self.thread=None;self.handles=[]
            try:
                flags=DWORD();win(GetHandleFlags(self.h,C.byref(flags)),'GetHandleInformation');need(not (flags.value&1),'job handle inheritable')
                info=EXT();info.BasicLimitInformation.LimitFlags=KILL_ON_JOB_CLOSE;win(SetJob(self.h,9,C.byref(info),C.sizeof(info)),'SetInformationJobObject')
                got=EXT();win(QueryJob(self.h,9,C.byref(got),C.sizeof(got),None),'QueryInformationJobObject');need(got.BasicLimitInformation.LimitFlags==KILL_ON_JOB_CLOSE,'unexpected job limit/breakaway flags')
                need(not self.member(Current()),'probe controller unexpectedly in fresh job')
            except BaseException:Close(self.h);self.h=None;raise
        def member(self,h):
            v=BOOL();win(InJob(h,self.h,C.byref(v)),'IsProcessInJob');return bool(v.value)
        def active(self):
            v=ACCOUNT();win(QueryJob(self.h,1,C.byref(v),C.sizeof(v),None),'JobObjectBasicAccountingInformation');return {'active':int(v.ActiveProcesses),'total':int(v.TotalProcesses),'terminated':int(v.TotalTerminatedProcesses)}
        def pids(self):
            cap=64
            while cap<=4096:
                buf=C.create_string_buffer(8+cap*C.sizeof(SIZE));received=DWORD();ok=QueryJob(self.h,3,buf,C.sizeof(buf),C.byref(received));assigned,count=(DWORD*2).from_buffer(buf)
                if ok:
                    need(count<=cap and count<=assigned,'invalid job process list');return sorted(int(x) for x in (SIZE*count).from_buffer(buf,8))
                if C.get_last_error()!=234:win(False,'JobObjectBasicProcessIdList')
                cap=max(cap*2,int(assigned))
            raise RuntimeError('job process list exceeds probe bound')
        def resume(self):
            need(self.root and self.thread and self.member(self.root) and not signaled(self.root),'root not verified before resume');need(Resume(self.thread)==1,'initial thread resume count unexpected');win(Close(self.thread),'CloseHandle initial thread');self.thread=None
        def drain(self):
            win(TerminateJob(self.h,91),'TerminateJobObject own unnamed job only')
            for h in ([self.root] if self.root else [])+self.handles:wait_exit(h,8)
        def snapshot(self):
            return {'time':time.time(),'accounting':self.active(),'pids':self.pids(),'root_signaled':None if not self.root else signaled(self.root),'member_handles_signaled':[signaled(h) for h in self.handles]}
        @staticmethod
        def snapshot_zero(s):return s['accounting']['active']==0 and not s['pids'] and s['root_signaled'] in (None,True) and all(s['member_handles_signaled'])
        def zero(self):return self.snapshot_zero(self.snapshot())


@dataclass(frozen=True)
class GuardPolicy:
    """Independent caller guard; callbacks are mandatory, not optional waivers.

    named_snapshot(known) returns (pid, name, created) rows; creation time
    is epoch seconds. A final empty snapshot is mandatory.
    resource_check(phase, root_pid) and observe_owned(pid, created) raise on
    any unsafe resource, process, or tool-origin observation, respectively.
    verify_tools() validates the caller's pinned executable/toolchain bytes.
    """
    named_snapshot: Callable
    resource_check: Callable
    observe_owned: Callable
    verify_tools: Callable
    expected_images: Mapping[str, Path]
    exact_arguments: Mapping[str, tuple[str, ...]]
    forbidden: frozenset[str] = guard.FORBIDDEN


class JobStageError(RuntimeError):
    """Stage failed; receipt preserves the failure independently of cleanup."""
    def __init__(self, receipt):
        super().__init__(receipt.get('error') or 'strict Job stage failed')
        self.receipt = receipt


def _checks(executable, argv, cwd, env, paths, policy, timeout):
    if os.name != 'nt' or C.sizeof(C.c_void_p) != 8:
        raise RuntimeError('Windows x64 Job Object support required; no fallback')
    if not isinstance(policy, GuardPolicy) or not all(callable(x) for x in (
        policy.named_snapshot, policy.resource_check, policy.observe_owned, policy.verify_tools
    )):
        raise ValueError('independent guard callbacks required')
    if not isinstance(argv, (list, tuple)) or not argv or not all(
        isinstance(x, str) and '\0' not in x for x in argv
    ) or Path(argv[0]) != executable:
        raise ValueError('exact explicit executable/argv required')
    if not executable.is_absolute() or executable.resolve(strict=True) != executable or not executable.is_file():
        raise ValueError('exact canonical executable required')
    if not cwd.is_absolute() or cwd.resolve(strict=True) != cwd or not cwd.is_dir():
        raise ValueError('exact canonical stage cwd required')
    if not isinstance(env, dict) or not env or not all(
        isinstance(k, str) and k and '=' not in k and isinstance(v, str) and '\0' not in k + v
        for k, v in env.items()
    ) or len({k.casefold() for k in env}) != len(env):
        raise ValueError('explicit unambiguous stage environment required')
    if not isinstance(timeout, (int, float)) or not 0 < timeout < float('inf'):
        raise ValueError('finite positive timeout required')
    if len(set(paths)) != len(paths):
        raise ValueError('stage evidence paths must be different')
    for path in paths:
        if not path.is_absolute() or path.parent.resolve(strict=True) != path.parent or path.exists():
            raise ValueError('fresh canonical evidence path required: ' + str(path))
    forbidden = guard.FORBIDDEN | frozenset(x.casefold() for x in policy.forbidden)
    if executable.name.casefold() in forbidden:
        raise ValueError('forbidden stage root')
    if not policy.expected_images or not all(
        isinstance(name, str) and name == name.casefold() and isinstance(path, Path)
        and path.is_absolute() and path.name.casefold() == name and path.resolve(strict=True) == path
        and path.is_file() and name not in forbidden
        for name, path in policy.expected_images.items()
    ):
        raise ValueError('exact non-forbidden tool image policy required')
    if policy.expected_images.get(executable.name.casefold()) != executable:
        raise ValueError('stage executable must be covered by exact image policy')
    if not all(name in policy.expected_images and isinstance(args, tuple) and all(isinstance(x, str) for x in args)
               for name, args in policy.exact_arguments.items()):
        raise ValueError('exact argument rules must belong to pinned images')
    if executable.name.casefold() in policy.exact_arguments and tuple(argv[1:]) != policy.exact_arguments[executable.name.casefold()]:
        raise ValueError('root arguments differ from exact policy')
    # The experimental native profile's proxy must never silently become a
    # generic rustup exception. A caller selecting it must pin its exact argv.
    if 'rustup.exe' in policy.expected_images and 'rustup.exe' not in policy.exact_arguments:
        raise ValueError('exact rustup.exe argument policy required')


def _hash(path):
    if path.is_file():
        with path.open('rb') as f:
            return hashlib.file_digest(f, 'sha256').hexdigest()
    return None


def run_stage(*, argv, executable: Path, cwd: Path, env: dict[str, str],
              stdout: Path, stderr: Path, iocp_log: Path, identity_log: Path,
              receipt_path: Path, timeout: float, policy: GuardPolicy):
    """Run one explicitly selected Job stage, never falling back to Popen.

    Caller must independently control outer resource/foreign-process policy;
    use a separately guarded outer stage for nested full pipeline admission.
    The receipt is written even when the stage fails or cleanup is required.
    No generated executable is implicitly executed; only the supplied argv.
    """
    _checks(executable, argv, cwd, env, (stdout, stderr, iocp_log, identity_log, receipt_path), policy, timeout)
    import psutil  # optional dependency of the explicitly selected Windows profile
    v = sys.modules[__name__]
    image_api = api('QueryFullProcessImageNameW', [HANDLE, DWORD, W.LPWSTR, C.POINTER(DWORD)], BOOL)
    forbidden = guard.FORBIDDEN | frozenset(x.casefold() for x in policy.forbidden)
    expected = dict(policy.expected_images)
    exact_args = dict(policy.exact_arguments)
    env = dict(env)
    argv = tuple(argv)

    def image_of(h):
        length = DWORD(32768)
        image = C.create_unicode_buffer(length.value)
        win(image_api(h, 0, image, C.byref(length)), 'candidate image query')
        return Path(image.value)

    class StageJob(Job):
        def __init__(self):
            super().__init__()
            self.capture_lock = threading.RLock()
            self.prior_live = {}
            self.capture_failure = None
            self.reader = None
            try:
                self.reader = Reader(v, self, iocp_log, self.capture_notice)
            except BaseException:
                Close(self.h)
                self.h = None
                raise

        def snapshot(self):
            # Hold the capture lock across roster and kernel count/list query.
            # No late capture can retroactively satisfy a previous snapshot.
            with self.capture_lock:
                handles = tuple(self.handles)
                root_state = None if not self.root else signaled(self.root)
                member_states = [signaled(h) for h in handles]
                roster = ([{'identity': identity(self.root), 'signaled': root_state, 'role': 'root'}]
                          if self.root else [])
                roster += [{'identity': identity(h), 'signaled': s, 'role': 'held'}
                           for h, s in zip(handles, member_states)]
                return {'time': time.time(), 'accounting': self.active(), 'pids': self.pids(),
                        'root_signaled': root_state, 'member_handles_signaled': member_states,
                        'held_roster': roster}

        def mark_post_parent_survivor(self, b):
            if self.root is None:
                return
            try:
                if guard.post_parent_live_observation(signaled(self.root), identity(self.root) == b['raw'],
                                                      signaled(b['handle'])):
                    need(identity(b['handle']) == b['raw'], 'post-parent exact handle changed')
                    b['post_parent_live'] = True
                    b['post_parent_observed_at'] = time.time()
                    if self.capture_failure is None:
                        self.capture_failure = f"live owned non-root after parent exit: pid={b['raw']['pid']}"
            except BaseException as ex:
                if self.capture_failure is None:
                    self.capture_failure = 'post-parent retained identity proof unavailable: ' + type(ex).__name__
            if self.capture_failure is not None and self.reader is not None:
                self.reader.error = self.capture_failure

        def capture_live(self, pid, origin='direct_named_handle'):
            with self.capture_lock:
                if pid in self.prior_live:
                    b = self.prior_live[pid]
                    need(identity(b['handle']) == b['raw'], 'retained handle identity changed')
                    self.mark_post_parent_survivor(b)
                    return b, False
                need(len(self.handles) < 4096, 'private job handle evidence bound exceeded')
                h = Open(QUERY_SYNC, False, pid)
                win(h, 'OpenProcess candidate (query/synchronize only)')
                try:
                    raw = identity(h)
                    need(raw['pid'] == pid and self.member(h) and not signaled(h), 'not exact live private job member')
                    path = image_of(h)
                    p = psutil.Process(pid)
                    created, name = p.create_time(), p.name()
                    n = name.casefold()
                    violation = (n in forbidden or guard.native_policy_missing(n, expected, exact_args)
                                 or (n in expected and (path != expected[n] or path.resolve() != path)))
                    if n in exact_args:
                        violation = violation or tuple(p.cmdline()[1:]) != exact_args[n]  # compare, never log arguments
                    need(p.pid == pid and name and path.name.casefold() == n and p.is_running()
                         and identity(h) == raw and self.member(h) and not signaled(h),
                         'candidate identity/name/member changed before binding')
                    b = {'handle': h, 'raw': raw, 'created': created, 'name': name, 'image': str(path),
                         'bound_at': time.time(), 'origin': origin, 'tool_violation': bool(violation)}
                    self.prior_live[pid] = b
                    self.handles.append(h)
                    self.mark_post_parent_survivor(b)
                    return b, True
                except BaseException:
                    Close(h)
                    raise

        def capture_notice(self, pid):
            try:
                b, new = self.capture_live(pid, origin='iocp_new_notice')
                return {'status': 'BOUND_LIVE_HANDLE' if new else 'ALREADY_BOUND_HANDLE',
                        'identity': b['raw'], 'creation_time': b['created'], 'name': b['name'],
                        'image': b['image'], 'bound_at': b['bound_at'], 'origin': b['origin'],
                        'forbidden': b['tool_violation'], 'post_parent_survivor': b.get('post_parent_live', False),
                        'post_parent_observed_at': b.get('post_parent_observed_at'),
                        'scope': 'exact prior live handle/name/FILETIME/member, not message PID identity'}
            except (OSError, psutil.Error, RuntimeError) as ex:
                # Missing notification identity is diagnostic, never ownership.
                return {'status': 'UNBOUND_NOTICE', 'pid': pid, 'error_type': type(ex).__name__,
                        'winerror': getattr(ex, 'winerror', None), 'errno': getattr(ex, 'errno', None),
                        'reason': str(ex), 'scope': 'notification only; no ownership'}

        def bind(self, pid):
            b, _ = self.capture_live(pid)
            need(not b.get('post_parent_live', False) and not b['tool_violation']
                 and not signaled(b['handle']) and self.member(b['handle']), 'named candidate not qualified/live')
            return b['handle'], b['raw']

        def start(self):
            need(self.root is None and self.active()['active'] == 0 and not self.pids(), 'job root not fresh')
            copies, size, allocated, attrs, pi = [], SIZE(), False, None, PI()
            with open(os.devnull, 'rb') as fi, stdout.open('xb') as fo, stderr.open('xb') as fe:
                try:
                    for f in (fi, fo, fe):
                        h = HANDLE()
                        win(Dup(Current(), HANDLE(msvcrt.get_osfhandle(f.fileno())), Current(), C.byref(h), 0, True, 2),
                            'duplicate private std handle')
                        copies.append(h.value)
                    ok = InitAttr(None, 2, 0, C.byref(size))
                    need(not ok and C.get_last_error() == 122 and 0 < size.value < 65536, 'attribute allocation query failed')
                    attrs = C.create_string_buffer(size.value)
                    win(InitAttr(attrs, 2, 0, C.byref(size)), 'InitializeProcThreadAttributeList')
                    allocated = True
                    jobs, std = (HANDLE * 1)(self.h), (HANDLE * 3)(*copies)
                    win(UpdateAttr(attrs, 0, JOB_LIST, C.cast(jobs, VOID), C.sizeof(jobs), None, None), 'creation-time job list unavailable')
                    win(UpdateAttr(attrs, 0, HANDLE_LIST, C.cast(std, VOID), C.sizeof(std), None, None), 'explicit private handle list unavailable')
                    start = STARTEX()
                    start.StartupInfo.cb = C.sizeof(start)
                    start.StartupInfo.dwFlags = STARTF_USESTDHANDLES
                    start.StartupInfo.hStdInput, start.StartupInfo.hStdOutput, start.StartupInfo.hStdError = copies
                    start.lpAttributeList = C.cast(attrs, VOID)
                    cmd = C.create_unicode_buffer(subprocess.list2cmdline(argv))
                    envbuf = C.create_unicode_buffer('\0'.join(f'{k}={env[k]}' for k in sorted(env, key=str.casefold)) + '\0\0')
                    win(CreateProcess(str(executable), cmd, None, None, True, CREATE_FLAGS, C.cast(envbuf, VOID),
                                      str(cwd), C.cast(C.byref(start), C.POINTER(START)), C.byref(pi)),
                        'creation-time nested job assignment failed (no fallback)')
                    self.root, self.thread = pi.hProcess, pi.hThread
                    x, path = identity(self.root), image_of(self.root)
                    need(x['pid'] == pi.dwProcessId and self.member(self.root) and not signaled(self.root)
                         and self.pids() == [x['pid']] and self.active()['active'] == 1 and path == executable,
                         'suspended root job/image admission not verified')
                    return {'identity': x, 'image': str(path), 'member': True, 'pre_resume': self.snapshot()}
                finally:
                    if allocated:
                        DeleteAttr(attrs)
                    for h in copies:
                        Close(h)

        def close(self):
            failure, before, final, cleanup = None, None, None, False
            try:
                if self.root and not signaled(self.root) and not self.member(self.root):
                    # Only the exact root handle returned by our own creation.
                    win(TerminateProcess(self.root, 92), 'terminate exact unadmitted own suspended root')
                    wait_exit(self.root, 8)
                before = self.snapshot()
                cleanup = not self.snapshot_zero(before)
                if cleanup:
                    self.drain()
                deadline = time.monotonic() + 6
                final = self.snapshot()
                while not self.snapshot_zero(final) and time.monotonic() < deadline:
                    time.sleep(.10)
                    final = self.snapshot()
                need(self.snapshot_zero(final), 'job/handles closure unproven')
            except BaseException as ex:
                failure = str(ex)
            try:
                if self.reader is not None:
                    self.reader.stop()
                final = self.snapshot()
                need(self.snapshot_zero(final), 'job/handles closure unproven after IOCP drain')
            except BaseException as ex:
                failure = (failure + '; ' if failure else '') + str(ex)
            self.close_receipt = {'cleanup_required': cleanup, 'before_cleanup': before,
                                  'before_handle_close': final, 'reader': self.reader.receipt(),
                                  'post_parent_capture_failure': self.capture_failure}
            # Never release retained process handles against a live reader.
            if self.reader.thread is not None and self.reader.thread.is_alive():
                raise RuntimeError(failure or 'IOCP reader still active')
            for h in ([self.thread] if self.thread else []) + ([self.root] if self.root else []) + self.handles:
                Close(h)
            if self.h:
                Close(self.h)
                self.h = None
            need(failure is None, failure or 'IOCP job closure failed')

    job, ledger, root, final, close_receipt, error = None, None, None, None, None, None
    status, closed, root_exit = 'FAIL_OR_INTERRUPTED', False, None
    after_root = []

    def record(data):
        with identity_log.open('a', encoding='utf-8', newline='\n') as f:
            f.write(json.dumps(data, sort_keys=True) + '\n')

    def sample(root_pid, after_parent=False):
        need(job.capture_failure is None, job.capture_failure or '')
        job.reader.healthy()
        policy.resource_check('sample', root_pid)
        with job.capture_lock:
            known = {(x.pid, x.created) for x in ledger.known.values()} | {(pid, b['created']) for pid, b in job.prior_live.items()}
        for pid, name, created in policy.named_snapshot(known):
            with job.capture_lock:
                decision = guard.seed_prior_binding(ledger, job.prior_live, pid, name, created)
                if decision is None:
                    decision = ledger.classify(pid, name, created)
            if decision['status'] != 'LIVE_OWNED':
                record({'time': time.time(), **decision})
            need(decision['status'] in ('LIVE_OWNED', 'BOUND_LIVE_JOB_MEMBER', 'CONFIRMED_OWNED_GONE'),
                 f"named job identity rejected: {decision['reason']} (pid={pid}, name={name})")
            if decision['status'] in ('LIVE_OWNED', 'BOUND_LIVE_JOB_MEMBER'):
                need(not after_parent and not (signaled(job.root) and not signaled(ledger.known[pid].handle)),
                     'live named job member observed after parent exit')
                # Preserve the exact retained identity if the process exits
                # between global snapshot and caller image observation.
                try:
                    p = psutil.Process(pid)
                    if p.create_time() == created and p.is_running():
                        policy.observe_owned(pid, created)
                    else:
                        need(signaled(ledger.known[pid].handle), 'named image identity changed')
                except psutil.NoSuchProcess:
                    need(signaled(ledger.known[pid].handle), 'named process gone without exact signaled handle')
        need(job.capture_failure is None, job.capture_failure or '')

    def post_guard(snapshot):
        with job.capture_lock:
            handles = ([job.root] if job.root else []) + list(job.handles)
            fresh = [{'identity': identity(h), 'signaled': signaled(h)} for h in handles]
            need(guard.post_handles_closed(snapshot, [x['signaled'] for x in fresh]), 'job member survived parent exit')
            need(guard.snapshot_held_roster_valid(snapshot, fresh), 'post-parent roster unbound/changed at captured snapshot')
        need(snapshot['accounting']['active'] <= len(snapshot['pids']), 'ambiguous active job accounting')

    try:
        policy.resource_check('preflight', None)
        policy.verify_tools()
        need(not list(policy.named_snapshot(set())), 'competing named process before job root')
        job = StageJob()
        ledger = guard.Ledger(job, psutil.Process, identity, signaled, gone_exceptions=(psutil.NoSuchProcess,), forbidden=forbidden)
        root = job.start()
        pid = root['identity']['pid']
        policy.resource_check('pre-resume', pid)
        job.reader.healthy()
        job.resume()
        deadline = time.monotonic() + timeout
        while not signaled(job.root):
            sample(pid)
            need(time.monotonic() < deadline, 'exact job stage timeout')
            time.sleep(.20)
        first = job.snapshot()  # first post-parent state before any slower callback
        after_root.append(first)
        record({'time': time.time(), 'status': 'FIRST_POST_ROOT_SNAPSHOT', 'snapshot': first})
        root_exit = exit_code(job.root)
        need(root_exit == 0, 'root exit ' + str(root_exit))
        post_guard(first)
        deadline = time.monotonic() + 6
        while True:
            sample(pid, after_parent=True)
            s = job.snapshot()
            after_root.append(s)
            post_guard(s)
            if job.snapshot_zero(s):
                final = s
                break
            need(time.monotonic() < deadline, 'natural job accounting did not converge')
            time.sleep(.10)
        decision, reason = guard.stage_disposition(root_exit, final['accounting']['active'], final['pids'],
                                                   job.snapshot_zero(final), ledger.rejected, list(policy.named_snapshot(set())))
        need(decision == 'PASS', reason)
        status = 'PASS'
    except BaseException as ex:
        error = str(ex)
    finally:
        try:
            if job is not None:
                job.close()
                close_receipt = job.close_receipt
                closed = True
                need(job.capture_failure is None, job.capture_failure or '')
                if status == 'PASS':
                    need(not close_receipt['cleanup_required'], 'natural job required forced cleanup')
                    policy.resource_check('closed', None)
                    policy.verify_tools()
                    need(not list(policy.named_snapshot(set())), 'competing named process at closure')
        except BaseException as ex:
            close_receipt = getattr(job, 'close_receipt', None)
            error = (error + '; ' if error else '') + str(ex)
            status = 'FAIL_OR_INTERRUPTED'
        receipt = {'status': status, 'error': error, 'closed': closed, 'root': root,
                   'root_exit': root_exit, 'after_root_samples': after_root, 'natural_final': final,
                   'close_receipt': close_receipt, 'named_rejections': [] if ledger is None else ledger.rejected,
                   'known_named_bindings': 0 if ledger is None else len(ledger.known),
                   'iocp_receipt': None if job is None else job.reader.receipt(),
                   'stdout_sha256': _hash(stdout), 'stderr_sha256': _hash(stderr),
                   'iocp_log_sha256': _hash(iocp_log), 'identity_log_sha256': _hash(identity_log),
                   'scope': 'exact private job containment + sampled named identity; not full module/identity trace'}
        with receipt_path.open('x', encoding='utf-8', newline='\n') as f:
            json.dump(receipt, f, indent=2, sort_keys=True)
            f.write('\n')
    if status != 'PASS' or not closed or error is not None:
        raise JobStageError(receipt)
    return receipt
